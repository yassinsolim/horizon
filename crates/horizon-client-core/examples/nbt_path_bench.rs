//! `NbtPath` reads and inserts over a player's save (`/execute if data`, `/data get`,
//! `/data modify ... append`): median time per call over repeated runs, allocations per call,
//! and an FNV-1a hash of every result, which must not change.
//!
//! cargo run --profile fast -p horizon-client-core --example nbt_path_bench
use horizon_client_core::nbt_path::NbtPath;
use horizon_client_core::snbt::to_snbt;
use horizon_core::nbt::{Tag, parse_snbt};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const CALLS: usize = 400;
const RUNS: usize = 25;

fn measure(name: &str, mut call: impl FnMut()) {
    call();
    let (allocs, bytes) = (
        ALLOCS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
    );
    call();
    let allocs = ALLOCS.load(Ordering::Relaxed) - allocs;
    let bytes = BYTES.load(Ordering::Relaxed) - bytes;
    let mut times: Vec<f64> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..CALLS {
                call();
            }
            start.elapsed().as_nanos() as f64 / CALLS as f64
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{name:<34} median {:>9.0} ns  best {:>9.0} ns  {allocs:>5} allocs {bytes:>7} B",
        times[RUNS / 2],
        times[0]
    );
}

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// A player's save with a full inventory of enchanted, named items.
fn player() -> Tag {
    let mut text = String::from(
        "{Health:20.0f,Pos:[1.5d,64.0d,-3.5d],Rotation:[0.0f,0.0f],UUID:[I;1,2,3,4],XpLevel:30,\
         Tags:[\"a\",\"b\"],SelectedItem:{id:\"minecraft:stick\",count:1},Inventory:[",
    );
    for slot in 0..36 {
        if slot > 0 {
            text.push(',');
        }
        text.push_str(&format!(
            "{{Slot:{slot}b,id:\"minecraft:item_{slot}\",count:{},components:{{\
             \"minecraft:enchantments\":{{\"minecraft:unbreaking\":3,\"minecraft:mending\":1}},\
             \"minecraft:custom_name\":\"Item number {slot}\",\"minecraft:damage\":{slot},\
             \"minecraft:custom_data\":{{owner:\"someone\",kind:{slot},flags:[1b,0b,1b]}}}}}}",
            slot + 1
        ));
    }
    text.push_str("]}");
    parse_snbt(&text).unwrap().0
}

fn main() {
    let player = player();
    let path = |text: &str| NbtPath::parse(text).unwrap();
    let mut results = String::new();

    for text in [
        "XpLevel",
        "UUID[2]",
        "Inventory[{Slot:8b}].components.\"minecraft:custom_data\".kind",
        "Inventory[].id",
        "SelectedItem.components.missing",
    ] {
        let path = path(text);
        measure(&format!("count {}", &text[..text.len().min(26)]), || {
            black_box(path.count(black_box(&player)));
        });
        measure(&format!("get   {}", &text[..text.len().min(26)]), || {
            let _ = black_box(path.get(black_box(&player)));
        });
        results.push_str(&format!("{} {:?}", path.count(&player), path.get(&player)));
    }

    // An append to a list of entries, undone so that each call starts the same.
    let mut root = player.clone();
    let value = [parse_snbt("{id:\"minecraft:stick\",count:1}").unwrap().0];
    let (list, last) = (path("Inventory"), path("Inventory[-1]"));
    results.push_str(&format!("{:?}", list.insert(-1, &mut root, &value)));
    results.push_str(&to_snbt(&root));
    results.push_str(&format!(
        "{:?}",
        path("XpLevel").insert(0, &mut root, &value)
    ));
    last.remove(&mut root);
    measure("insert Inventory, remove last", || {
        black_box(list.insert(-1, &mut root, &value)).unwrap();
        last.remove(&mut root);
    });
    assert_eq!(root, player);
    println!("results {:016x}", hash(&results));
}

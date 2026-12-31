//! `snbt_text::to_snbt` and `to_snbt_utf16` over a player's save and a chunk's arrays: median
//! time per call over repeated runs, allocations per call, and an FNV-1a hash of the text,
//! which must not change.
//!
//! cargo run --profile fast -p horizon-world --example snbt_text_bench
use horizon_core::nbt::{Tag, parse_snbt};
use horizon_world::snbt_text::{to_snbt, to_snbt_utf16};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const CALLS: usize = 200;
const RUNS: usize = 25;

fn measure(name: &str, mut call: impl FnMut()) {
    call();
    let allocs = ALLOCS.load(Ordering::Relaxed);
    call();
    let allocs = ALLOCS.load(Ordering::Relaxed) - allocs;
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
        "{name:<18} median {:>9.0} ns  best {:>9.0} ns  {allocs:>5} allocs",
        times[RUNS / 2],
        times[0]
    );
}

fn hash(units: impl IntoIterator<Item = u16>) -> u64 {
    units.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, unit| {
        (h ^ u64::from(unit)).wrapping_mul(0x100_0000_01b3)
    })
}

fn player() -> Tag {
    let mut text = String::from(
        "{Health:20.0f,Pos:[1.5d,64.0d,-3.5d],Rotation:[12.25f,-3.5f],UUID:[I;1,-2,3,-4],\
         XpLevel:30,Time:-123456789L,Air:300s,Note:\"tab\\tand 'quotes'\",Inventory:[",
    );
    for slot in 0..36 {
        if slot > 0 {
            text.push(',');
        }
        text.push_str(&format!(
            "{{Slot:{slot}b,id:\"minecraft:item_{slot}\",count:{},components:{{\
             \"minecraft:enchantments\":{{\"minecraft:unbreaking\":3,\"minecraft:mending\":1}},\
             \"minecraft:custom_name\":\"Item number {slot}\",\"minecraft:damage\":{slot}}}}}",
            slot + 1
        ));
    }
    text.push_str("]}");
    parse_snbt(&text).unwrap().0
}

fn arrays() -> Tag {
    let word = |i: u64| (i + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    Tag::compound([
        (
            "longs",
            Tag::LongArray((0..256).map(|i| word(i) as i64).collect()),
        ),
        (
            "ints",
            Tag::IntArray((0..256).map(|i| (word(i) >> 32) as i32).collect()),
        ),
        (
            "bytes",
            Tag::ByteArray((0..256).map(|i| (word(i) >> 56) as u8).collect()),
        ),
    ])
}

fn main() {
    for (name, tag) in [("player", player()), ("arrays", arrays())] {
        measure(name, || {
            black_box(to_snbt(black_box(&tag)));
        });
        measure(&format!("{name} utf16"), || {
            black_box(to_snbt_utf16(black_box(&tag)));
        });
        println!(
            "{name} text {:016x} units {:016x}",
            hash(to_snbt(&tag).encode_utf16()),
            hash(to_snbt_utf16(&tag))
        );
    }
}

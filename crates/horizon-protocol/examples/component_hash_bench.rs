//! `Hashed::create` over the stacks a container click hashes: median time per stack over
//! repeated runs, allocations per stack, and every hash folded together, which must not change.
//!
//! cargo run --profile fast -p horizon-protocol --example component_hash_bench
use horizon_core::nbt::Tag;
use horizon_protocol::item::{Component, Hashed, Names, Stack, component as kind};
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

const CALLS: usize = 2000;
const RUNS: usize = 25;

struct Numbered;
impl Names for Numbered {
    fn name(&self, registry: &str, id: i32) -> Option<String> {
        Some(format!("{registry}_{id}"))
    }
}

fn text(s: &str) -> Tag {
    Tag::String(s.into())
}

fn main() {
    let tool = {
        let mut stack = Stack::new(1, 1);
        stack.added.push((kind::DAMAGE, Component::Int(120)));
        stack.added.push((
            kind::ENCHANTMENTS,
            Component::Enchantments(vec![(0, 5), (1, 3), (2, 1), (3, 2)]),
        ));
        stack.added.push((kind::REPAIR_COST, Component::Int(7)));
        stack
    };
    let named = {
        let mut stack = Stack::new(2, 1);
        let line = |s: &str| {
            Tag::compound([
                ("text", text(s)),
                ("color", text("gray")),
                ("italic", Tag::Byte(0)),
            ])
        };
        stack
            .added
            .push((kind::CUSTOM_NAME, Component::Text(line("The Long Blade"))));
        stack.added.push((
            kind::LORE,
            Component::Lore(vec![
                line("Forged a long time ago"),
                line("in a cave far away"),
                line("Right click to use"),
            ]),
        ));
        stack
    };
    let data = {
        let mut stack = Stack::new(3, 1);
        let entry = |i: i32| {
            Tag::compound([
                ("id", text("custom:ability")),
                ("level", Tag::Int(i)),
                ("cooldown", Tag::Long(i64::from(i) * 100)),
                ("uuid", Tag::IntArray(vec![i, 2, 3, 4])),
            ])
        };
        stack.added.push((
            kind::CUSTOM_DATA,
            Component::Nbt(Tag::compound([
                ("abilities", Tag::List((0..8).map(entry).collect())),
                ("owner", text("someone")),
            ])),
        ));
        stack
    };
    let mut folded = 0u64;
    for (name, stack) in [("tool", tool), ("named", named), ("custom data", data)] {
        let call = || black_box(Hashed::create(black_box(&stack), &Numbered));
        let hashed = format!("{:?}", call());
        folded = hashed.bytes().fold(folded, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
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
            "{name:<12} median {:>7.0} ns  best {:>7.0} ns  {allocs:>4} allocs",
            times[RUNS / 2],
            times[0]
        );
    }
    println!("hashes {folded:016x}");
}

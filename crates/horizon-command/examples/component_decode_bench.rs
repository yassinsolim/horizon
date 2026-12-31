//! Times decoding text components the way commands and item data do (`component::decode`). Prints
//! one time and one hash of the results per workload, so two builds can be compared.
//!
//! `cargo run --release -p horizon-command --example component_decode_bench`
use horizon_command::{component::decode, snbt::parse_fully};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

fn main() {
    let plain = r#"{text:"Hello",color:"gold",bold:true}"#.to_owned();
    let part = r#"{text:"part",color:"red",hover_event:{action:"show_text",value:{text:"more"}}}"#;
    let flat = format!(r#"{{text:"",extra:[{}]}}"#, [part; 20].join(","));
    let mut nested = plain.clone();
    for _ in 0..8 {
        nested = format!(r#"{{text:"level",color:"blue",extra:[{nested}]}}"#);
    }
    let refused = nested.replace("bold:true", r#"color:"no such colour""#);
    for (name, snbt, rounds) in [
        ("string", r#""Hello""#, 400_000u32),
        ("plain", &plain, 200_000),
        ("flat_20_parts", &flat, 8_000),
        ("nested_8_levels", &nested, 8_000),
        ("refused_8_levels", &refused, 40),
    ] {
        let tag = parse_fully(snbt).expect("valid SNBT");
        let mut hash = DefaultHasher::new();
        decode(&tag).hash(&mut hash);
        let start = Instant::now();
        for _ in 0..rounds {
            let _ = black_box(decode(black_box(&tag)));
        }
        let each = start.elapsed().as_secs_f64() * 1e6 / f64::from(rounds);
        println!("{name} {each:.3} us {:016x}", hash.finish());
    }
}

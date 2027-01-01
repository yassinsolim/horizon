use horizon_core::color::{hsv_to_argb, rgb_color_from_tag};
use horizon_core::nbt::Tag;

/// `Mth.hsvToArgb` at the sectors of full saturation and value: each sector's
/// own colour, the value channel at the sector's start and the wrap of hue
/// 1.0, whose `f` runs past the sector table just as Java's `(int)` cast makes
/// it.
#[test]
fn the_six_hue_sectors_are_the_canonical_colors() {
    for (hue, argb) in [
        (0.0, 0x00FF0000),       // (v, t, p)
        (2.0 / 6.0, 0x0000FF00), // (p, v, t)
        (0.5, 0x0000FFFF),       // (p, q, v)
        (4.0 / 6.0, 0x000000FF), // (t, p, v)
        (5.0 / 6.0, 0x00FF00FF), // (v, p, q)
        (1.0, 0x00FFFF00),       // f = 6.0: t spills over
    ] {
        assert_eq!(hsv_to_argb(hue, 1.0, 1.0, 0), argb, "hue {hue}");
    }
}

/// A mid-sector hue and the Now-Playing call's own mix: every channel takes
/// Java's truncating cast and 0.5 × 255 becomes 127.
#[test]
fn mixed_hues_and_channel_truncation() {
    assert_eq!(hsv_to_argb(0.5, 0.7, 0.6, 255), 0xFF2D9999);
    assert_eq!(hsv_to_argb(0.25, 0.5, 0.5, 0), 0x005F7F3F);
}

/// `hue * 6` past one turn wraps with Java's truncated modulo, and `f` goes
/// negative exactly as the Java `(int)` cast and subtraction make it.
#[test]
fn a_hue_above_one_wraps_like_javas_int_cast() {
    assert_eq!(hsv_to_argb(1.2, 1.0, 1.0, 0), 0x0000FF00);
    assert_eq!(hsv_to_argb(2.5, 1.0, 1.0, 0), 0x000000FF);
}

/// Only the low eight bits of the alpha reach the color.
#[test]
fn the_alpha_is_masked_to_eight_bits() {
    assert_eq!(hsv_to_argb(0.0, 1.0, 1.0, 300), 0x2CFF0000);
    assert_eq!(hsv_to_argb(0.0, 1.0, 1.0, 255), 0xFFFF0000);
}

/// `ExtraCodecs.RGB_COLOR_CODEC`: a boxed number keeps all its bits (no alpha
/// forced onto it), float channels are floored and masked, not clamped.
#[test]
fn boxed_numbers_keep_their_bits_and_float_channels_floor_and_mask() {
    assert_eq!(
        rgb_color_from_tag(&Tag::Int(0x80AA_0012u32.cast_signed())),
        Some(0x80AA_0012u32.cast_signed())
    );
    assert_eq!(rgb_color_from_tag(&Tag::Int(-6265536)), Some(-6265536));
    assert_eq!(rgb_color_from_tag(&Tag::Byte(-2)), Some(-2));
    // A boxed double reads the whole number with Java's cast: -0.25 -> 0.
    assert_eq!(
        rgb_color_from_tag(&Tag::Double((-0.25f64).to_bits())),
        Some(0)
    );
    // 0.25 -> 63, 0.5 -> 127, 0.75 -> 191; alpha 255.
    let floats = Tag::List(vec![
        Tag::Float(0.25f32.to_bits()),
        Tag::Float(0.5f32.to_bits()),
        Tag::Float(0.75f32.to_bits()),
    ]);
    assert_eq!(
        rgb_color_from_tag(&floats),
        Some(0xFF3F7FBFu32.cast_signed())
    );
    // A negative channel floors below zero and wraps at 8 bits: -0.25 -> 192.
    let negative = Tag::List(vec![
        Tag::Float((-0.25f32).to_bits()),
        Tag::Float(0.0f32.to_bits()),
        Tag::Float(0.5f32.to_bits()),
    ]);
    assert_eq!(
        rgb_color_from_tag(&negative),
        Some(0xFFC0007Fu32.cast_signed())
    );
    // Past 255 wraps: 300.0 -> 212.
    let big = Tag::List(vec![
        Tag::Float(300.0f32.to_bits()),
        Tag::Float(0.0f32.to_bits()),
        Tag::Float(0.0f32.to_bits()),
    ]);
    assert_eq!(rgb_color_from_tag(&big), Some(0xFFD40000u32.cast_signed()));
}

/// The float forms read exactly three channels, from a list, a byte array, an
/// int array and a long array; the wrong length or a nested compound is
/// refused. A byte array's bytes go through `i8`, so 128 reads as -128.
#[test]
fn the_array_forms_read_three_channels_and_the_rest_is_refused() {
    let bytes = |v: &[u8]| rgb_color_from_tag(&Tag::ByteArray(v.to_vec()));
    assert_eq!(bytes(&[64, 128, 192]), Some(0xFFC08040u32.cast_signed()));
    assert_eq!(bytes(&[64, 128]), None);
    let ints = |v: &[i32]| rgb_color_from_tag(&Tag::IntArray(v.to_vec()));
    assert_eq!(ints(&[64, 128, 192]), Some(0xFFC08040u32.cast_signed()));
    assert_eq!(ints(&[64, 128]), None);
    assert_eq!(ints(&[64, 128, 192, 1]), None);
    let longs = |v: &[i64]| rgb_color_from_tag(&Tag::LongArray(v.to_vec()));
    assert_eq!(longs(&[64, 128, 192]), Some(0xFFC08040u32.cast_signed()));
    assert_eq!(rgb_color_from_tag(&Tag::String("red".into())), None);
    assert_eq!(rgb_color_from_tag(&Tag::Compound(Default::default())), None);
}

//! Number arrays as bytes: NBT arrays, packed chunk storage.

/// Values converted per copy: enough for the compiler to use vector
/// instructions, small enough that a four-int UUID array stays cheap.
const BLOCK: usize = 16;

/// Append each value's `N` bytes to `out`, growing it at most once and
/// checking its capacity per block instead of per value.
pub fn extend_number_bytes<T: Copy, const N: usize>(
    out: &mut Vec<u8>,
    values: &[T],
    to_bytes: impl Fn(T) -> [u8; N],
) {
    out.reserve(values.len() * N);
    let (blocks, rest) = values.as_chunks::<BLOCK>();
    for block in blocks {
        out.extend_from_slice(block.map(&to_bytes).as_flattened());
    }
    for &value in rest {
        out.extend_from_slice(&to_bytes(value));
    }
}

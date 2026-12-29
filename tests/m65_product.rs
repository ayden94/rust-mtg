use num_bigint::BigUint;

#[path = "../src/life.rs"]
pub mod life;
#[path = "../src/numbers.rs"]
pub mod numbers;

#[test]
fn multiply_padded_and_wide_operands_matches_canonical_biguint_digits() {
    let operands = [
        vec![],
        vec![0; 128],
        vec![1],
        vec![0, 1, 0, 0],
        vec![u32::MAX],
        vec![u32::MAX; 129],
        vec![0, u32::MAX, 0, 7, 0, 0],
        (0..257u32).map(|i| i.wrapping_mul(2654435761)).collect(),
    ];
    for a in &operands {
        for b in &operands {
            let expected = BigUint::new(a.clone()) * BigUint::new(b.clone());

            let product = numbers::multiply(a, b);

            assert_eq!(product, expected.to_u32_digits(), "{a:?} * {b:?}");
        }
    }
}

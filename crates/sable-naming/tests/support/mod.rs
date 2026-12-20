// Keep each parameterized fixture independently filterable in the test harness.
macro_rules! cases {
    ($group:ident ($($arg:ident: $ty:ty),*) $body:block
        $($case:ident ($($value:expr),*);)*) => {
        mod $group {
            use super::*;
            fn check($($arg: $ty),*) $body

            $(
                #[test]
                fn $case() {check($($value),*);}
            )*
        }
    }
}

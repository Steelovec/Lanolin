// Automatically skipped cases: []
#[test]
fn recorded_cases() {
    trycmd::TestCases::new()
        .register_bin(
            "lanolin",
            std::path::Path::new(env!("CARGO_BIN_EXE_lanolin")),
        )
        .case("../app-cases/*.toml");
}

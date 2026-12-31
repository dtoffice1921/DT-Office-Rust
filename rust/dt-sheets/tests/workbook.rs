use std::path::Path;
use std::process::Command;

#[test]
fn vietnamese_workbook_preserves_dimensions_and_tab_states() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ha-long.xlsx");
    let sheets = dt_sheets::inspect(&path).unwrap();
    assert_eq!(sheets.len(), 3);
    assert_eq!(sheets[0].name, "Ngân sách");
    assert_eq!((sheets[0].rows, sheets[0].columns), (6, 4));
    assert_eq!(sheets[1].name, "Tổng hợp");
    assert!(sheets[1].active && !sheets[1].hidden);
    assert_eq!(sheets[2].name, "Ghi chú");
    assert!(sheets[2].hidden && !sheets[2].active);
}

#[test]
fn cli_reports_bad_arguments_and_unreadable_files() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_dt-sheets"))
            .args(args)
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(run(&[]), Some(2));
    assert_eq!(run(&["a", "b"]), Some(2));
    assert_eq!(run(&["does-not-exist.xlsx"]), Some(1));
}

//! Read-only desktop integration for the existing workbook engine.
use std::path::Path;
use std::sync::atomic::AtomicBool;
use xlsx_sidecar::{SidecarError, WorkbookSessions};

#[derive(Debug, PartialEq, Eq)]
pub struct SheetInfo {
    pub name: String,
    pub rows: usize,
    pub columns: usize,
    pub hidden: bool,
    pub active: bool,
}

pub fn inspect(path: &Path) -> Result<Vec<SheetInfo>, SidecarError> {
    let mut sessions = WorkbookSessions::new();
    let workbook =
        sessions.open_with_locale(path, "vi", Some("dd/MM/yyyy"), &AtomicBool::new(false))?;
    sessions.close(&workbook.session_id)?;
    Ok(workbook
        .sheets
        .into_iter()
        .enumerate()
        .map(|(index, sheet)| SheetInfo {
            name: sheet.name,
            rows: sheet.row_count,
            columns: sheet.column_count,
            hidden: sheet.hidden,
            active: index == workbook.active_tab,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_bundled_workbook_without_modifying_it() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/shell/build/shell-new/blank.xlsx");
        let before = std::fs::read(&file).unwrap();
        let sheets = inspect(&file).unwrap();
        assert!(!sheets.is_empty());
        assert_eq!(sheets.iter().filter(|s| s.active).count(), 1);
        assert!(sheets.iter().all(|s| !s.name.is_empty()));
        assert_eq!(std::fs::read(file).unwrap(), before);
    }

    #[test]
    fn invalid_inputs_are_errors() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(inspect(&root.join("missing.xlsx")).is_err());
        assert!(inspect(&root.join("Cargo.toml")).is_err());
    }
}

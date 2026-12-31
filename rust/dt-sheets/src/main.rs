use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let (Some(file), None) = (args.next(), args.next()) else {
        eprintln!("Cách dùng: dt-sheets <tệp.xlsx>");
        return ExitCode::from(2);
    };
    match dt_sheets::inspect(Path::new(&file)) {
        Ok(sheets) => {
            println!(
                "DT Sheets {} · {} trang tính",
                env!("CARGO_PKG_VERSION"),
                sheets.len()
            );
            for sheet in sheets {
                let marker = if sheet.active { "*" } else { " " };
                let hidden = if sheet.hidden { " (ẩn)" } else { "" };
                println!(
                    "{marker} {:?}{hidden} · {} hàng × {} cột",
                    sheet.name, sheet.rows, sheet.columns
                );
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Không thể đọc bảng tính: {:?}", err.to_string());
            ExitCode::FAILURE
        }
    }
}

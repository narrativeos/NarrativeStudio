//! 导入相位：文件字节 → 编码解码 → 文本块切分 → 落库。
//!
//! Web 面的 `POST /api/projects` 走这里；桌面端 `import_text_file` 的
//! 语义与它相同（本地路径读出字节后进同一套解析）——同一份字节经两面
//! 导入，分析读到的「读不到就不猜」形态因此逐字节一致。

use studio_core::project::Project;
use studio_import::{decode_text_file, format_of_file_name, parse_plain_text};
use studio_storage::{create, save_document};

/// 一次文本导入。文件名定格式（.md / .markdown / .txt）与缺省项目名；
/// 字节走 `encoding_rs` 那条路——GB18030/GBK/GB2312 都在内。
/// `project_name` 给 Web 面留口子：浏览器里文件名可以不在场，名字由
/// 上传表单带。
///
/// 整段在一把锁内完成：导入是一次性动作，解析纯函数不碰存储，
/// 切相位没有意义——与统计/AI 那两条「prepare 锁内、compute 锁外」
/// 的路是不同形状的活。
pub fn import_text_file(
    conn: &mut duckdb::Connection,
    file_name: &str,
    bytes: &[u8],
    project_name: Option<&str>,
) -> Result<Project, String> {
    let format = format_of_file_name(file_name).ok_or_else(|| {
        format!("{file_name} 不是可导入的文本文件（支持 .md / .markdown / .txt）")
    })?;

    let decoded = decode_text_file(bytes).map_err(|e| e.to_string())?;

    // 与桌面端同一句话：文件名杆是项目名——导 `出版学导论.md` 得到
    // 《出版学导论》，不逼用户再起名。
    let title = project_name
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            std::path::Path::new(file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "Imported Text".to_string())
        });

    let doc = parse_plain_text(&title, &decoded.text, format).map_err(|e| e.to_string())?;

    let mut project = Project::new(&title);
    project.source_path = Some(file_name.to_string());
    let project = create(conn, &project).map_err(|e| e.to_string())?;
    save_document(conn, project.project_id, &doc, None).map_err(|e| e.to_string())?;

    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded_conn() -> duckdb::Connection {
        let path = std::env::temp_dir().join(format!(
            "studio-import-test-{}.duckdb",
            uuid::Uuid::new_v4()
        ));
        let conn = duckdb::Connection::open(&path).expect("open temp db");
        studio_storage::run_migrations(&conn).expect("migrations");
        conn
    }

    #[test]
    fn bytes_from_the_desktop_path_import_the_same() {
        let mut conn = seeded_conn();
        let text = "从前有座山，山里有座庙。\n\n".repeat(20);
        let project = import_text_file(&mut conn, "出版学导论.md", text.as_bytes(), None)
            .expect("import");
        assert_eq!(project.name, "出版学导论");
        let listed = studio_storage::list(&mut conn).expect("list");
        assert_eq!(listed.len(), 1);
    }

    #[test]
    fn the_web_face_can_name_the_book() {
        let mut conn = seeded_conn();
        let project = import_text_file(
            &mut conn,
            "untitled.txt",
            "从前有座山……\n\n".repeat(10).as_bytes(),
            Some("合稿 3.0"),
        )
        .expect("import");
        assert_eq!(project.name, "合稿 3.0");
    }

    #[test]
    fn unknown_extensions_are_refused_with_the_reason() {
        let mut conn = seeded_conn();
        let err = import_text_file(&mut conn, "书稿.docx", "正文".as_bytes(), None)
            .expect_err("docx 不该进");
        assert!(err.contains("不是可导入的文本文件"), "拒绝带原因：{err}");
    }
}
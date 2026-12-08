//! MCP 面的集成测试：真库、真迁移、真种子文档，直接打工具方法。
//!
//! 工具方法就是普通的 async 方法（`#[tool]` 只是登记路由，不改调用
//! 形态），所以这里不起 stdio 进程——测的是同一套 pipeline 相位在
//! agent 面上的语义：缓存感知、绝不出网、掉书点名。真端点的 Deep
//! 八任务验收在 studio-app 的 `test_deep_tier_end_to_end` 里。

use std::sync::{Arc, Mutex};

use duckdb::Connection;
use rmcp::handler::server::wrapper::Parameters;
use uuid::Uuid;

use studio_mcp::StudioTools;

fn seeded_tools() -> (StudioTools, String) {
    let db_path = std::env::temp_dir().join(format!("studio-mcp-test-{}.duckdb", Uuid::new_v4()));
    let conn = Connection::open(&db_path).expect("open temp db");
    studio_storage::run_migrations(&conn).expect("migrations");
    let project = studio_core::project::Project::new("MCP 测试项目");
    let project = studio_storage::create(&conn, &project).expect("create project");
    let text = "从前有座山，山里有座庙。庙里老和尚讲故事：从前有座山……\n\n".repeat(50);
    let doc = studio_import::parse_txt("测试稿", &text).expect("parse txt");
    studio_storage::save_document(&conn, project.project_id, &doc, None).expect("save document");
    let tools = StudioTools::new(Arc::new(Mutex::new(conn)));
    (tools, project.project_id.to_string())
}

#[tokio::test]
async fn the_agent_face_sees_the_same_database() {
    let (tools, pid) = seeded_tools();

    // 列表：种子项目在场，字段是 agent 要的清单。
    let listing = tools.list_projects().await.expect("list");
    let list: Vec<serde_json::Value> = serde_json::from_str(&listing).expect("json");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["name"], "MCP 测试项目");
    assert_eq!(list[0]["project_id"], pid);

    // 分析：首访现算并落缓存——再读一次就是缓存。
    let arg = studio_mcp::AnalyzeArg {
        project_id: pid.clone(),
        force: false,
    };
    let first = tools.analyze_project(Parameters(arg)).await.expect("analyze");
    let mut analysis: serde_json::Value = serde_json::from_str(&first).expect("json");
    assert_eq!(analysis["cached"], false, "首访是现算");
    analysis.as_object_mut().expect("obj").remove("cached");
    let second = tools
        .analyze_project(Parameters(studio_mcp::AnalyzeArg {
            project_id: pid.clone(),
            force: false,
        }))
        .await
        .expect("analyze again");
    let mut analysis2: serde_json::Value = serde_json::from_str(&second).expect("json");
    assert_eq!(analysis2["cached"], true, "次访读缓存");
    analysis2.as_object_mut().expect("obj").remove("cached");
    assert_eq!(analysis, analysis2, "缓存感知：两次读到的应是同一份");

    // AI 缓存：还没生成过——未生成是诚实的答案，不是错误。
    let bundle = tools
        .get_ai_analysis(Parameters(studio_mcp::ProjectArg {
            project_id: pid.clone(),
        }))
        .await
        .expect("ai read");
    let bundle: serde_json::Value = serde_json::from_str(&bundle).expect("json");
    assert!(bundle.as_object().expect("bundle obj").contains_key("voice_ai"));

    // 报告：AI 缺失时照样出——单项目报告的语义是「没生成就没有这节」，
    // 「未生成」点名是对比页的语义。报告铁律：绝不因 AI 缺席而坑。
    let report = tools
        .report_markdown(Parameters(studio_mcp::ProjectArg {
            project_id: pid.clone(),
        }))
        .await
        .expect("report");
    let report: serde_json::Value = serde_json::from_str(&report).expect("json");
    let markdown = report["markdown"].as_str().expect("markdown");
    assert!(markdown.contains("MCP 测试项目"), "报告点名项目");
    assert!(report["title"].as_str().unwrap_or("").contains("MCP 测试项目"));

    // 对比：少于两个项目就是参数错误，带原话。
    let err = tools
        .compare_report(Parameters(studio_mcp::CompareArg {
            project_ids: vec![pid.clone()],
        }))
        .await
        .expect_err("一个项目不该出对比");
    assert!(err.message.contains("至少"), "错误带原话：{}", err.message);

    // 坏 id：400 语义的 invalid_params，不是内部炸。
    let err = tools
        .analyze_project(Parameters(studio_mcp::AnalyzeArg {
            project_id: "不是-uuid".to_string(),
            force: false,
        }))
        .await
        .expect_err("坏 id 该拒");
    assert!(err.message.contains("UUID"), "拒绝带原因：{}", err.message);
}
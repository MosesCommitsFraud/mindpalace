//! Prints the Markdown mirror of a mindpalace.json as JSON (for comparing with the Electron app).
fn main() {
    let path = std::env::args().nth(1).expect("path to mindpalace.json");
    let data = mindpalace_core::model::MindpalaceData::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    println!("{}", serde_json::to_string(&mindpalace_core::markdown::build_markdown_files(&data)).unwrap());
}

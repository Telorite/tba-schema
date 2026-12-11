//! Generative specimen round-trip: seeded synthetic Client TU
//! (generated handlers/serializers with known ground truth) ->
//! real Clang AST dumps -> extractor binary -> Observed IR
//! compared against the generator's hand-recorded expectations.
//!
//! Expectations are computed from generator parameters only,
//! never from extractor output. Skipped visibly without clang++.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const TD_FAKE: &str = r#"
namespace td {
using string = std::string;
struct Slice {
  Slice();
  Slice(const char *s);
  bool empty() const;
  bool operator==(const char *other) const;
  std::string str() const;
  operator bool() const;
};
template <class T> T to_integer(Slice);
template <class T> T clamp(T v, T lo, T hi);
struct Status {
  static Status Error(int code, const char *msg);
  static Status OK();
  bool is_error() const;
  explicit operator bool() const;
};
template <class T> struct Result {
  Result() {}
  Result(Status) {}
  Result(T) {}
  bool ok() const;
  T &operator*();
  explicit operator bool() const;
};
template <class T> struct object_ptr {};
namespace td_api {
struct Function {};
"#;

const TD_FAKE_TAIL: &str = r#"
}  // namespace td_api
template <class T, class... A> object_ptr<T> make_object(A &&...);
struct JsonObjectScope {
  template <class V> void operator()(const char *key, V value);
};
struct JsonTrue {};
template <class T> struct JsonBool { JsonBool(T); };
}  // namespace td
"#;

#[derive(Clone, Debug)]
enum GenKind {
    Clamp { field: String, default: i64, min: i64, max: i64 },
    Required { field: String },
    Dep { cond: String, field: String },
    RequestType { ty: String },
}

fn generate(rng: &mut Rng, n: usize) -> (String, String, Vec<(usize, GenKind)>) {
    let mut header = String::from("#pragma once\n#include <cstdint>\n#include <map>\n#include <memory>\n#include <string>\n");
    header.push_str(TD_FAKE);
    for i in 0..n {
        header.push_str(&format!("struct GenType{i} {{}};\n"));
    }
    header.push_str(TD_FAKE_TAIL);
    header.push_str(r#"
namespace telegram_bot_api {
class Query {
 public:
  td::Slice arg(td::Slice key) const;
  td::Slice method() const;
  bool has_arg(td::Slice key) const;
};
struct PromisedQueryPtr {
  Query *operator->() const;
  Query *get() const;
};
class Client {
 public:
  static int32_t get_integer_arg(const Query *query, td::Slice field_name, int32_t default_value,
                                 int32_t min_value, int32_t max_value);
  static td::Result<td::Slice> get_required_string_arg(const Query *query, td::Slice field_name);
  static bool to_bool(td::Slice value);
  bool init_methods();
"#);
    for i in 0..n {
        header.push_str(&format!("  td::Status process_gen{i}_query(PromisedQueryPtr &query);\n"));
    }
    for i in 0..n {
        header.push_str(&format!(
            "  class JsonGen{i} {{\n   public:\n    void store(td::JsonObjectScope *scope) const {{\n      auto object = *scope;\n      object(\"type\", \"gen{i}\");\n      object(\"id\", id_);\n      if (show_) {{\n        object(\"opt{i}\", id_);\n      }}\n    }}\n    bool show_{{false}};\n    int64_t id_{{0}};\n  }};\n"
        ));
    }
    header.push_str(" private:\n  std::map<std::string, td::Status (Client::*)(PromisedQueryPtr &)> methods_;\n};\n}  // namespace telegram_bot_api\n");

    let mut cpp = String::from(
        r##"#include "Client.h"
namespace td {
Slice::Slice() = default;
Slice::Slice(const char *) {}
bool Slice::empty() const { return true; }
bool Slice::operator==(const char *) const { return false; }
std::string Slice::str() const { return {}; }
Slice::operator bool() const { return false; }
Status Status::Error(int, const char *) { return {}; }
Status Status::OK() { return {}; }
bool Status::is_error() const { return false; }
Status::operator bool() const { return true; }
}  // namespace td
namespace telegram_bot_api {
int32_t Client::get_integer_arg(const Query *query, td::Slice field_name, int32_t default_value,
                                int32_t min_value, int32_t max_value) {
  auto s_arg = query->arg(field_name);
  auto value = s_arg.empty() ? default_value : td::to_integer<int32_t>(s_arg);
  return td::clamp(value, min_value, max_value);
}
td::Result<td::Slice> Client::get_required_string_arg(const Query *query, td::Slice field_name) {
  auto s_arg = query->arg(field_name);
  if (s_arg.empty()) {
    return td::Status::Error(400, "required");
  }
  return s_arg;
}
bool Client::to_bool(td::Slice value) { return value.str() == "true"; }
bool Client::init_methods() {
"##,
    );
    for i in 0..n {
        cpp.push_str(&format!("  methods_.emplace(\"gen{i}\", &Client::process_gen{i}_query);\n"));
    }
    cpp.push_str("  return true;\n}\n");

    let mut oracle: Vec<(usize, GenKind)> = Vec::new();
    for i in 0..n {
        let kind = match rng.below(4) {
            0 => {
                let lo = rng.below(50) as i64 - 10;
                let hi = lo + 1 + rng.below(1000) as i64;
                let def = lo + rng.below((hi - lo + 1) as u64) as i64;
                GenKind::Clamp { field: format!("arg{i}"), default: def, min: lo, max: hi }
            }
            1 => GenKind::Required { field: format!("arg{i}") },
            2 => GenKind::Dep { cond: format!("cond{i}"), field: format!("arg{i}") },
            _ => GenKind::RequestType { ty: format!("GenType{i}") },
        };
        let body = match &kind {
            GenKind::Clamp { field, default, min, max } => {
                let def_lit = if *default < 0 {
                    format!("-{}", -default)
                } else {
                    default.to_string()
                };
                format!("  auto v = get_integer_arg(query.get(), \"{field}\", {def_lit}, {min}, {max});\n  (void)v;\n")
            }
            GenKind::Required { field } => {
                format!("  auto v = get_required_string_arg(query.get(), \"{field}\");\n  (void)v;\n")
            }
            GenKind::Dep { cond, field } => format!(
                "  if (query->has_arg(\"{cond}\")) {{\n    auto v = get_required_string_arg(query.get(), \"{field}\");\n    (void)v;\n  }}\n"
            ),
            GenKind::RequestType { ty } => {
                format!("  auto o = td::make_object<td::td_api::{ty}>();\n  (void)o;\n")
            }
        };
        cpp.push_str(&format!(
            "td::Status Client::process_gen{i}_query(PromisedQueryPtr &query) {{\n{body}  return td::Status::OK();\n}}\n"
        ));
        oracle.push((i, kind));
    }
    cpp.push_str("}  // namespace telegram_bot_api\n");
    (header, cpp, oracle)
}

#[test]
fn generative_specimen_round_trip() {
    let clang = std::env::var_os("CLANGXX")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| PathBuf::from("/usr/bin/clang++").exists().then(|| PathBuf::from("/usr/bin/clang++")));
    let Some(clang) = clang else {
        assert!(
            std::env::var_os("TBA_CPP_REQUIRE_CLANG").is_none(),
            "TBA_CPP_REQUIRE_CLANG set but no clang++ found (CLANGXX or /usr/bin/clang++)"
        );
        if std::env::var_os("TBA_CPP_SKIP_CLANG_SPECIMENS").is_some() {
            eprintln!("skipping generative specimen: disabled by env");
            return;
        }
        eprintln!("skipping generative specimen: no clang++");
        return;
    };
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pid = std::process::id();
    let root = manifest.join(format!("target/test-tmp/specimen-gen-{pid}"));
    let src_dir = root.join("telegram-bot-api/telegram-bot-api");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(root.join("build-server")).unwrap();

    let mut rng = Rng(0xC0FFEE12_3456789A);
    let (header, cpp, oracle) = generate(&mut rng, 80);
    std::fs::write(src_dir.join("Client.h"), &header).unwrap();
    std::fs::write(src_dir.join("Client.cpp"), &cpp).unwrap();
    let compile_db = serde_json::json!([{
        "directory": src_dir.to_string_lossy(),
        "file": src_dir.join("Client.cpp").to_string_lossy(),
        "arguments": [clang.to_string_lossy(), "-std=c++17", "-fsyntax-only",
                      "-I", src_dir.to_string_lossy(), src_dir.join("Client.cpp").to_string_lossy()]
    }]);
    std::fs::write(
        root.join("build-server/compile_commands.json"),
        serde_json::to_string(&compile_db).unwrap(),
    )
    .unwrap();
    let out = root.join("observed-ir.json");
    let status = Command::new(env!("CARGO_BIN_EXE_tba-cpp-extractor"))
        .args(["--root", &root.to_string_lossy(), "--out", &out.to_string_lossy(), "--refresh"])
        .current_dir(manifest)
        .status()
        .expect("run extractor binary");
    assert!(status.success(), "extractor failed on generated specimen");
    let obs: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let methods = obs["methods"].as_array().unwrap();
    let find_method = |i: usize| {
        methods
            .iter()
            .find(|m| m["registered_name"] == format!("gen{i}"))
            .unwrap_or_else(|| panic!("gen{i} method missing"))
    };
    for (i, kind) in &oracle {
        let m = find_method(*i);
        match kind {
            GenKind::Clamp { field, default, min, max } => {
                let read = m["arg_reads"].as_array().unwrap().iter()
                    .find(|a| a["field"] == *field)
                    .unwrap_or_else(|| panic!("gen{i} clamp read {field} missing"));
                assert_eq!(read["helper"], "get_integer_arg");
                let args: Vec<&str> = read["args"].as_array().unwrap().iter().filter_map(|a| a.as_str()).collect();
                assert!(args.iter().any(|a| *a == format!("int:{default}")), "gen{i} default {args:?}");
                assert!(args.iter().any(|a| *a == format!("int:{min}")), "gen{i} min {args:?}");
                assert!(args.iter().any(|a| *a == format!("int:{max}")), "gen{i} max {args:?}");
            }
            GenKind::Required { field } => {
                let read = m["arg_reads"].as_array().unwrap().iter()
                    .find(|a| a["field"] == *field)
                    .unwrap_or_else(|| panic!("gen{i} required read {field} missing"));
                assert_eq!(read["helper"], "get_required_string_arg");
            }
            GenKind::Dep { cond, field } => {
                let deps = m["dependencies"].as_array().unwrap();
                assert!(
                    deps.iter().any(|d| d["condition_field"] == *cond
                        && d["conditioned_fields"].as_array().unwrap().iter().any(|f| f == field)),
                    "gen{i} dependency missing: {deps:?}"
                );
            }
            GenKind::RequestType { ty } => {
                assert!(
                    m["request_types"].as_array().unwrap().iter().any(|t| t == ty),
                    "gen{i} request type {ty} missing: {:?}",
                    m["request_types"]
                );
            }
        }
        // Serializer discriminator + conditional field for every i.
        let ser = obs["serializers"].as_array().unwrap().iter()
            .find(|s| s["class"] == format!("JsonGen{i}"))
            .unwrap_or_else(|| panic!("JsonGen{i} serializer missing"));
        let fields = ser["fields"].as_array().unwrap();
        let type_field = fields.iter().find(|f| f["key"] == "type").expect("type field");
        assert_eq!(type_field["const_value"], format!("gen{i}"));
        let opt = fields.iter().find(|f| f["key"] == format!("opt{i}")).expect("opt field");
        assert!(!opt["conditions"].as_array().unwrap().is_empty(), "gen{i} opt must be conditional");
    }
}

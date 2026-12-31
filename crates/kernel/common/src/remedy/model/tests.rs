use super::*;

const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

#[derive(serde::Serialize)]
struct Reply {
    id: Data<String>,
    title: String,
    files: Vec<Data<String>>,
    fields: std::collections::BTreeMap<String, serde_json::Value>,
    span: crate::SourceSpan,
    path: crate::ProjectPath,
    note: Option<String>,
    edit: Option<Data<serde_json::Value>>,
}

fn reply() -> Reply {
    Reply {
        id: Data(KEY.to_string()),
        title: format!("Bar {KEY}"),
        files: vec![Data(format!("spec/{KEY}/a.spec"))],
        fields: [(
            KEY.to_string(),
            serde_json::json!([format!("name {KEY}"), 1]),
        )]
        .into(),
        span: crate::SourceSpan {
            file: crate::Sym::new(&format!("spec/{KEY}/a.spec")),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 2,
        },
        path: crate::ProjectPath::absolute(std::path::Path::new(&format!("/{KEY}"))),
        note: Some(format!("a\\t{KEY}\u{1b}")),
        edit: Some(Data(serde_json::json!({"new_text": KEY}))),
    }
}

/// The type routes: a model reads a [`Data`] member, a span and a path exact, every other string masked through
/// the display door, each map's key as a value; a program reads the same reply as serde writes it, every key whole.
#[test]
fn a_model_reads_data_exact_and_prose_masked_by_type() {
    let model = for_model(&reply()).unwrap();
    assert_eq!(model["id"], KEY);
    assert_eq!(model["files"][0], format!("spec/{KEY}/a.spec"));
    assert_eq!(model["span"]["file"], format!("spec/{KEY}/a.spec"));
    assert!(model["path"].as_str().unwrap().contains(KEY), "{model}");
    assert_eq!(model["edit"]["new_text"], KEY);
    assert_eq!(model["title"], "Bar ‹masked›");
    // A key behind a written escape is masked, and an ESC is written as its escape (the display door).
    assert_eq!(model["note"], "a\\t‹masked›\\u{1b}");
    assert_eq!(
        model["fields"],
        serde_json::json!({"‹masked›": ["name ‹masked›", 1]})
    );
    let program = serde_json::to_value(reply()).unwrap();
    assert_eq!(program["title"], format!("Bar {KEY}"));
    assert_eq!(
        program["fields"][KEY],
        serde_json::json!([format!("name {KEY}"), 1])
    );
    assert_eq!(program["id"], KEY);
    assert_eq!(
        program["span"],
        serde_json::json!({"file": format!("spec/{KEY}/a.spec"), "start_line": 1, "start_col": 1, "end_line": 1, "end_col": 2})
    );
    // Every shape serde writes: unit and newtype variants, tuples, a char and a number.
    #[derive(serde::Serialize)]
    enum Shapes {
        Unit,
        Wrapped(String),
        Pair(String, Data<String>),
        Named { text: String, at: u32 },
    }
    let shapes = for_model(&(
        Shapes::Unit,
        Shapes::Wrapped(KEY.into()),
        Shapes::Pair(KEY.into(), Data(KEY.into())),
        Shapes::Named {
            text: KEY.into(),
            at: 3,
        },
        'x',
    ))
    .unwrap();
    assert_eq!(
        shapes,
        serde_json::json!(["Unit", {"Wrapped": "‹masked›"}, {"Pair": ["‹masked›", KEY]}, {"Named": {"text": "‹masked›", "at": 3}}, "x"])
    );
}

/// A map's key is read as a value is (D-30(2)): prose through the display door, at any depth, in the value and in
/// the text a model reads; two keys the door writes the same stay two members; a program reads every key whole.
#[test]
fn a_model_reads_a_key_as_a_value_is() {
    let other = "ghp_Zq9kPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    let value = serde_json::json!({
        KEY: 1,
        other: 2,
        format!("see {KEY}"): {"a\u{1b}": 3, "plain": [{KEY: 4}]},
    });
    let model = for_model(&value).unwrap();
    let keys = |value: &Value| -> std::collections::BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(
        keys(&model),
        ["‹masked›", "‹masked› (2)", "see ‹masked›"]
            .map(String::from)
            .into(),
        "{model}"
    );
    assert_eq!(
        model["see ‹masked›"],
        serde_json::json!({"a\\u{1b}": 3, "plain": [{"‹masked›": 4}]}),
        "{model}"
    );
    let text = Reader::Model.json(&value).unwrap();
    assert!(!text.contains("ghp_"), "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), model);
    assert_eq!(serde_json::to_value(&value).unwrap(), value);
}

/// Keys the door writes alike are numbered with the first `(n)` no key of their map holds (D-32(4)): a key the door
/// leaves as it is (one its writer wrote, `‹masked› (2)` included) is never renamed, so it names its own member; and
/// the members keep the order their map writes them in.
#[test]
fn a_key_the_door_leaves_as_it_is_is_never_renamed() {
    /// A map written in the order its pairs are given.
    struct Pairs(Vec<(String, u8)>);
    impl serde::Serialize for Pairs {
        fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_map(self.0.iter().map(|(key, value)| (key, value)))
        }
    }
    let other = "ghp_Zq9kPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    let pairs = Pairs(vec![
        ("‹masked›".to_string(), 0),
        (KEY.to_string(), 1),
        ("‹masked› (2)".to_string(), 2),
        (other.to_string(), 3),
    ]);
    assert_eq!(
        Reader::Model.json(&pairs).unwrap(),
        r#"{"‹masked›":0,"‹masked› (3)":1,"‹masked› (2)":2,"‹masked› (4)":3}"#
    );
    // A guest's sorted map (serde_json's): `ghp_…` keys sort before the guest's own `‹masked› (2)`.
    let value = serde_json::json!({"‹masked› (2)": "real", KEY: 1, other: 2, "big": 0});
    assert_eq!(
        Reader::Model.json(&value).unwrap(),
        r#"{"big":0,"‹masked›":2,"‹masked› (3)":1,"‹masked› (2)":"real"}"#
    );
    let model = for_model(&value).unwrap();
    assert_eq!(model["‹masked› (2)"], "real", "{model}");
    // A program reads every key as written.
    assert_eq!(serde_json::to_value(&value).unwrap(), value);
}

/// A key marked [`Data`], by its type or by [`data_keys`], is exact to a model; its value is read as its type says;
/// a program reads the same map.
#[test]
fn a_model_reads_a_key_marked_data_exact() {
    #[derive(serde::Serialize)]
    struct Typed {
        ids: std::collections::BTreeMap<Data<String>, String>,
        #[serde(serialize_with = "data_keys")]
        fields: std::collections::BTreeMap<String, String>,
        #[serde(serialize_with = "data_keys")]
        counts: std::collections::BTreeMap<&'static str, u8>,
    }
    let typed = Typed {
        ids: [(Data(KEY.to_string()), format!("see {KEY}"))].into(),
        fields: [(KEY.to_string(), KEY.to_string())].into(),
        counts: [(KEY, 3)].into(),
    };
    let expected = |shown: &str| serde_json::json!({"ids": {KEY: format!("see {shown}")}, "fields": {KEY: shown}, "counts": {KEY: 3}});
    assert_eq!(for_model(&typed).unwrap(), expected("‹masked›"));
    assert_eq!(serde_json::to_value(&typed).unwrap(), expected(KEY));
}

/// A document made for a model as text keeps the order its type writes (as a program's text does), and a raw
/// value spliced into it (a pack's export, made for the model already) as it is.
#[test]
fn a_model_s_text_keeps_the_type_s_order_and_a_raw_value_as_it_is() {
    #[derive(serde::Serialize)]
    struct Pack<'a> {
        route: Data<&'a str>,
        title: &'a str,
        graph: &'a serde_json::value::RawValue,
    }
    let raw = format!("{{\"id\":\"{KEY}\"}}");
    let graph = serde_json::value::RawValue::from_string(raw.clone()).unwrap();
    let pack = Pack {
        route: Data(KEY),
        title: KEY,
        graph: &graph,
    };
    assert_eq!(
        Reader::Model.json(&pack).unwrap(),
        format!("{{\"route\":\"{KEY}\",\"title\":\"‹masked›\",\"graph\":{raw}}}")
    );
    assert_eq!(
        Reader::Program.json(&pack).unwrap(),
        format!("{{\"route\":\"{KEY}\",\"title\":\"{KEY}\",\"graph\":{raw}}}")
    );
    // Indented, in the same order.
    assert_eq!(
        Reader::Model.json_pretty(&pack).unwrap(),
        format!("{{\n  \"route\": \"{KEY}\",\n  \"title\": \"‹masked›\",\n  \"graph\": {raw}\n}}")
    );
    assert_eq!(
        Reader::Program.json_pretty(&pack).unwrap(),
        serde_json::to_string_pretty(&pack).unwrap()
    );
    assert_eq!(Reader::Model.prose(KEY), "‹masked›");
    assert_eq!(Reader::Program.prose(KEY), KEY);
}

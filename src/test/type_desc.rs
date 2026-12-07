//! `TypeDesc` composes every column type's shape, round-trips through its
//! canonical text form, and matches what the derive assembles.
use crate as pco_pack;
use crate::{PcoPack, PcoSerde, TypeDesc, TypeField, TypeVariant};

#[test]
fn scalars_round_trip_through_text() {
    let scalars = [
        TypeDesc::I8,
        TypeDesc::I16,
        TypeDesc::I32,
        TypeDesc::I64,
        TypeDesc::U8,
        TypeDesc::U16,
        TypeDesc::U32,
        TypeDesc::U64,
        TypeDesc::F16,
        TypeDesc::F32,
        TypeDesc::F64,
        TypeDesc::Bool,
        TypeDesc::Str,
        TypeDesc::Bytes,
        TypeDesc::Uuid,
        TypeDesc::Json,
        TypeDesc::Time,
        TypeDesc::Timeline,
    ];
    for desc in scalars {
        let text = desc.to_string();
        assert_eq!(TypeDesc::parse(&text).unwrap(), desc, "round trip {text}");
    }
}

#[test]
fn text_aliases_map_to_canonical_descriptions() {
    assert_eq!(TypeDesc::parse("SmolStr").unwrap(), TypeDesc::Str);
    assert_eq!(TypeDesc::parse("chrono::DateTime<Utc>").unwrap(), TypeDesc::Time);
    assert_eq!(TypeDesc::parse("::std::string::String").unwrap(), TypeDesc::Str);
    assert_eq!(
        TypeDesc::parse("HashMap<::std::primitive::i64, String>").unwrap(),
        TypeDesc::map(TypeDesc::I64, TypeDesc::Str)
    );
    assert_eq!(
        TypeDesc::parse("std::collections::BTreeMap<String, u32>").unwrap(),
        TypeDesc::btree_map(TypeDesc::Str, TypeDesc::U32)
    );
}

#[test]
fn containers_round_trip_through_text() {
    let nested = TypeDesc::option(TypeDesc::vec(TypeDesc::Tuple(vec![TypeDesc::Str, TypeDesc::F64])));
    assert_eq!(nested.to_string(), "Option<Vec<(String, f64)>>");
    assert_eq!(TypeDesc::parse(&nested.to_string()).unwrap(), nested);

    let map = TypeDesc::map(TypeDesc::Str, TypeDesc::vec(TypeDesc::option(TypeDesc::U32)));
    assert_eq!(map.to_string(), "HashMap<String, Vec<Option<u32>>>");
    assert_eq!(TypeDesc::parse(&map.to_string()).unwrap(), map);

    let empty = TypeDesc::struct_desc("Empty", vec![]);
    assert_eq!(empty.to_string(), "struct {}");
    assert_eq!(TypeDesc::parse("struct {}").unwrap(), TypeDesc::struct_desc("", vec![]));
}

#[test]
fn enum_text_pins_implicit_discriminants_only_when_needed() {
    let seq = TypeDesc::enum_desc(
        "",
        vec![
            TypeVariant::new("Idle", 0, None),
            TypeVariant::new("Busy", 1, Some(TypeDesc::I64)),
            TypeVariant::new("Done", 2, None),
        ],
    );
    assert_eq!(seq.to_string(), "enum { Idle, Busy(i64), Done }");
    assert_eq!(TypeDesc::parse(&seq.to_string()).unwrap(), seq);

    let skipped = TypeDesc::enum_desc(
        "",
        vec![
            TypeVariant::new("First", 7, None),
            TypeVariant::new("Second", 8, None),
            TypeVariant::new("Gap", 40, None),
        ],
    );
    assert_eq!(skipped.to_string(), "enum { First = 7, Second, Gap = 40 }");
    assert_eq!(TypeDesc::parse(&skipped.to_string()).unwrap(), skipped);
}

#[test]
fn tuple_descriptions_are_limited_to_the_implemented_arities() {
    assert!(TypeDesc::tuple(vec![]).is_none());
    assert!(TypeDesc::tuple(vec![TypeDesc::I64]).is_none());
    assert!(TypeDesc::tuple(vec![TypeDesc::I64; 7]).is_none());
    assert_eq!(TypeDesc::tuple(vec![TypeDesc::I64, TypeDesc::Str]).unwrap(), TypeDesc::parse("(i64, String)").unwrap());
}

#[test]
fn discriminants_at_the_i64_edge_stay_parseable() {
    let top = TypeDesc::enum_desc("", vec![TypeVariant::new("Max", i64::MAX, None)]);
    assert_eq!(TypeDesc::parse(&top.to_string()).unwrap(), top);
    assert!(TypeDesc::parse("enum { A = 9223372036854775807, B }").is_err());
}

#[test]
fn parse_errors_name_the_position_and_type() {
    assert!(TypeDesc::parse("Widget").unwrap_err().to_string().contains("unknown type \"Widget\""));
    assert!(TypeDesc::parse("Option<i64, i64>").unwrap_err().to_string().contains("takes 1 type argument"));
    assert!(TypeDesc::parse("(i64)").unwrap_err().to_string().contains("2 to 6 elements"));
    assert!(TypeDesc::parse("i64 extra").unwrap_err().to_string().contains("unexpected text"));
    assert!(TypeDesc::parse("").unwrap_err().to_string().contains("expected a name"));
    assert!(TypeDesc::parse("struct { x }").unwrap_err().to_string().contains("expected \":\""));
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct Inner {
    label: String,
    score: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
enum Mode {
    #[default]
    Idle,
    Busy(Inner),
    Done,
}

#[derive(Clone, Debug, PartialEq, Default, PcoPack)]
struct Wire {
    id: i64,
    mode: Mode,
    history: Vec<Inner>,
    tags: Option<std::collections::BTreeMap<String, u32>>,
    span: crate::Timeline,
}

#[test]
fn derive_assembles_the_full_shape() {
    let expected = TypeDesc::struct_desc(
        "Wire",
        vec![
            TypeField::new("id", TypeDesc::I64),
            TypeField::new(
                "mode",
                TypeDesc::enum_desc(
                    "Mode",
                    vec![
                        TypeVariant::new("Idle", 0, None),
                        TypeVariant::new(
                            "Busy",
                            1,
                            Some(TypeDesc::struct_desc(
                                "Inner",
                                vec![
                                    TypeField::new("label", TypeDesc::Str),
                                    TypeField::new("score", TypeDesc::option(TypeDesc::F64)),
                                ],
                            )),
                        ),
                        TypeVariant::new("Done", 2, None),
                    ],
                ),
            ),
            TypeField::new(
                "history",
                TypeDesc::vec(TypeDesc::struct_desc(
                    "Inner",
                    vec![
                        TypeField::new("label", TypeDesc::Str),
                        TypeField::new("score", TypeDesc::option(TypeDesc::F64)),
                    ],
                )),
            ),
            TypeField::new("tags", TypeDesc::option(TypeDesc::btree_map(TypeDesc::Str, TypeDesc::U32))),
            TypeField::new("span", TypeDesc::Timeline),
        ],
    );
    assert_eq!(<Wire as PcoSerde>::type_desc(), expected);

    // Round-tripped text keeps everything but the Rust item names.
    let text = expected.to_string();
    let reparsed = TypeDesc::parse(&text).unwrap();
    assert_eq!(reparsed.to_string(), text);
    assert_eq!(
        reparsed,
        TypeDesc::struct_desc(
            "",
            vec![
                TypeField::new("id", TypeDesc::I64),
                TypeField::new(
                    "mode",
                    TypeDesc::enum_desc(
                        "",
                        vec![
                            TypeVariant::new("Idle", 0, None),
                            TypeVariant::new(
                                "Busy",
                                1,
                                Some(TypeDesc::struct_desc(
                                    "",
                                    vec![
                                        TypeField::new("label", TypeDesc::Str),
                                        TypeField::new("score", TypeDesc::option(TypeDesc::F64))
                                    ]
                                ))
                            ),
                            TypeVariant::new("Done", 2, None)
                        ]
                    )
                ),
                TypeField::new(
                    "history",
                    TypeDesc::vec(TypeDesc::struct_desc(
                        "",
                        vec![
                            TypeField::new("label", TypeDesc::Str),
                            TypeField::new("score", TypeDesc::option(TypeDesc::F64))
                        ]
                    ))
                ),
                TypeField::new("tags", TypeDesc::option(TypeDesc::btree_map(TypeDesc::Str, TypeDesc::U32))),
                TypeField::new("span", TypeDesc::Timeline)
            ]
        )
    );
}

#[test]
fn every_leaf_impl_describes_its_storage_domain() {
    assert_eq!(bool::type_desc(), TypeDesc::Bool);
    assert_eq!(i8::type_desc(), TypeDesc::I8);
    assert_eq!(u64::type_desc(), TypeDesc::U64);
    assert_eq!(half::f16::type_desc(), TypeDesc::F16);
    assert_eq!(f32::type_desc(), TypeDesc::F32);
    assert_eq!(f64::type_desc(), TypeDesc::F64);
    assert_eq!(String::type_desc(), TypeDesc::Str);
    assert_eq!(smol_str::SmolStr::type_desc(), TypeDesc::Str);
    assert_eq!(serde_bytes::ByteBuf::type_desc(), TypeDesc::Bytes);
    assert_eq!(uuid::Uuid::type_desc(), TypeDesc::Uuid);
    assert_eq!(serde_json::Value::type_desc(), TypeDesc::Json);
    assert_eq!(chrono::DateTime::<chrono::Utc>::type_desc(), TypeDesc::Time);
    assert_eq!(crate::Timeline::type_desc(), TypeDesc::Timeline);
    assert_eq!(<Vec<i64>>::type_desc(), TypeDesc::vec(TypeDesc::I64));
    assert_eq!(<Option<String>>::type_desc(), TypeDesc::option(TypeDesc::Str));
    assert_eq!(<(i64, String)>::type_desc(), TypeDesc::Tuple(vec![TypeDesc::I64, TypeDesc::Str]));
    assert_eq!(<std::collections::HashMap<String, i64>>::type_desc(), TypeDesc::map(TypeDesc::Str, TypeDesc::I64));
    assert_eq!(
        <std::collections::BTreeMap<String, i64>>::type_desc(),
        TypeDesc::btree_map(TypeDesc::Str, TypeDesc::I64)
    );
}

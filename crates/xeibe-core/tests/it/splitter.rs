//! The feature-boundary splitter (`docs/architecture.md`,
//! "Feature-boundary splitter").
//!
//! The splitter never parses features. It recognizes member containers, cuts
//! the stream into chunks of whole features at the first boundary after
//! `target_chunk_bytes`, and gives every chunk the namespace declarations it
//! needs to be parsed on its own.

use xeibe_core::{Error, MemberRule, QName, SplitterOptions, ns};
use xeibe_testkit::gml;

use crate::support::{feature_names, features, one_feature_per_chunk, split, try_split};

fn parcels(count: usize) -> Vec<String> {
    (0..count)
        .map(|i| {
            gml::feature(
                "Parcel",
                &format!("p{i}"),
                &format!("<app:area>{i}</app:area>"),
            )
        })
        .collect()
}

fn refs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

#[test]
fn defaults_follow_the_documented_ranges() {
    let options = SplitterOptions::default();
    assert!(
        (1 << 20..=8 << 20).contains(&options.target_chunk_bytes),
        "the default chunk size is a few MB, got {}",
        options.target_chunk_bytes
    );
    assert!(
        options.layers.is_none(),
        "a scan reads every layer unless a read sets a filter"
    );
    // The built-in rules cover the containers every GML/WFS version uses.
    let rules = &options.member_rules;
    let has = |rule: MemberRule| rules.contains(&rule);
    assert!(has(MemberRule::OnePerElement(QName::new(
        Some(ns::GML_32),
        "featureMember"
    ))));
    assert!(has(MemberRule::OnePerElement(QName::new(
        Some(ns::GML),
        "featureMember"
    ))));
    assert!(has(MemberRule::ManyPerElement(QName::new(
        Some(ns::GML_32),
        "featureMembers"
    ))));
    assert!(has(MemberRule::OnePerElement(QName::new(
        Some(ns::WFS_20),
        "member"
    ))));
    // The GML SF profile's own collections (OGC 10-100r3 §8.4.2).
    assert!(has(MemberRule::OnePerElementInRootNamespace(
        "featureMember".into()
    )));
    // CityGML's `CityModel` (1.0, 2.0, 3.0).
    for core in ns::CITYGML_CORE {
        assert!(has(MemberRule::OnePerElement(QName::new(
            Some(core),
            "cityObjectMember"
        ))));
    }
}

#[test]
fn splits_a_citygml_city_model() {
    let document = gml::citygml2_city_model(&[
        r#"<bldg:Building gml:id="b1"/>"#,
        r#"<bldg:Building gml:id="b2"/>"#,
    ]);
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(feature_names(&chunks), ["Building", "Building"]);
}

#[test]
fn an_empty_city_model_is_an_empty_collection() {
    // GUGiK's map sheets without buildings.
    let chunks = split(&gml::citygml2_city_model(&[]), one_feature_per_chunk());
    assert!(feature_names(&chunks).is_empty());
}

#[test]
fn the_appearances_of_a_city_model_are_counted_not_split() {
    // `app:appearanceMember` (1.0, 2.0) and 3.0's `appearanceMember` hold
    // textures and materials, not features. An appearance inside a feature
    // is part of it.
    let appearance = |member: &str, xmlns: &str| {
        format!(
            "<{member} xmlns:app=\"{xmlns}\"><app:Appearance><app:theme>t</app:theme>\
             </app:Appearance></{member}>"
        )
    };
    let document = gml::citygml2_city_model(&[
        r#"<bldg:Building gml:id="b1"><app:appearance xmlns:app="http://www.opengis.net/citygml/appearance/2.0"/></bldg:Building>"#,
    ])
    .replace(
        "</core:CityModel>",
        &(appearance("app:appearanceMember", ns::CITYGML_APPEARANCE[1])
            + &appearance("app:appearanceMember", ns::CITYGML_APPEARANCE[0])
            + &appearance("core:appearanceMember", "http://other.example/app")
            + "</core:CityModel>"),
    );
    let mut splitter = xeibe_core::FeatureSplitter::new(
        document.as_bytes(),
        xeibe_core::SourceId(0),
        one_feature_per_chunk(),
    );
    let chunks: Vec<_> = splitter.by_ref().collect::<Result<_, _>>().expect("splits");
    assert_eq!(feature_names(&chunks), ["Building"]);
    // `core` is CityGML 2.0's core here, whose appearances are in the
    // appearance module: its `appearanceMember` is no CityGML one.
    assert_eq!(splitter.appearance_members(), 2);

    let citygml3 = format!(
        "<CityModel xmlns=\"{}\" xmlns:app=\"x\"><appearanceMember><app:Appearance/>\
         </appearanceMember></CityModel>",
        ns::CITYGML_CORE[2]
    );
    let mut splitter = xeibe_core::FeatureSplitter::new(
        citygml3.as_bytes(),
        xeibe_core::SourceId(0),
        one_feature_per_chunk(),
    );
    assert!(splitter.by_ref().all(|chunk| chunk.is_ok()));
    assert_eq!(splitter.appearance_members(), 1);
}

#[test]
fn splits_feature_members() {
    let features = parcels(3);
    let document = gml::gml32_collection(&refs(&features));
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(feature_names(&chunks), ["Parcel", "Parcel", "Parcel"]);
    assert_eq!(chunks.len(), 3, "one chunk per feature at this chunk size");
}

#[test]
fn splits_a_feature_members_container() {
    let features = parcels(3);
    let document = gml::gml32_collection_members(&refs(&features));
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(feature_names(&chunks), ["Parcel", "Parcel", "Parcel"]);
}

#[test]
fn splits_wfs_20_members_and_wfs_11_feature_members() {
    let features = parcels(2);
    let wfs20 = gml::wfs20_collection(
        r#"numberMatched="unknown" numberReturned="2""#,
        &refs(&features),
    );
    assert_eq!(
        feature_names(&split(&wfs20, one_feature_per_chunk())),
        ["Parcel"; 2]
    );

    let wfs11 = gml::wfs11_collection(r#"numberOfFeatures="2""#, &refs(&features));
    assert_eq!(
        feature_names(&split(&wfs11, one_feature_per_chunk())),
        ["Parcel"; 2]
    );
}

#[test]
fn reads_the_document_header_before_the_first_feature() {
    let features = parcels(1);
    let document = gml::collection(
        ns::GML_32,
        "gml:featureMember",
        &refs(&features),
        r#" xsi:schemaLocation="http://example.com/app app.xsd""#,
        "",
    );
    let mut splitter = xeibe_core::FeatureSplitter::new(
        document.as_bytes(),
        xeibe_core::SourceId(0),
        SplitterOptions::default(),
    );
    let header = splitter.header().expect("a header");
    assert_eq!(
        header.root,
        QName::new(Some(ns::GML_32), "FeatureCollection")
    );
    assert_eq!(
        header.schema_location.as_deref(),
        Some("http://example.com/app app.xsd")
    );
    assert!(!header.fme_produced);
    assert_eq!(
        header.namespaces.resolve_prefix(Some("app")),
        Some(gml::APP)
    );
}

#[test]
fn header_keeps_the_wfs_response_attributes() {
    // Paging reads these (`docs/wfs.md`).
    let features = parcels(2);
    let document = gml::wfs20_collection(
        r#"numberMatched="17" numberReturned="2" next="http://example.com/next""#,
        &refs(&features),
    );
    let mut splitter = xeibe_core::FeatureSplitter::new(
        document.as_bytes(),
        xeibe_core::SourceId(0),
        SplitterOptions::default(),
    );
    let header = splitter.header().expect("a header");
    let attribute = |local: &str| {
        header
            .wfs_attributes
            .iter()
            .find(|(name, _)| &*name.local == local)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(attribute("numberMatched"), Some("17"));
    assert_eq!(attribute("numberReturned"), Some("2"));
    assert_eq!(attribute("next"), Some("http://example.com/next"));
}

#[test]
fn header_flags_fme_produced_documents() {
    // The FME namespace on the root changes the axis-order decision.
    let features = parcels(1);
    let document = gml::fme_collection(&refs(&features));
    let mut splitter = xeibe_core::FeatureSplitter::new(
        document.as_bytes(),
        xeibe_core::SourceId(0),
        SplitterOptions::default(),
    );
    assert!(splitter.header().expect("a header").fme_produced);
}

#[test]
fn chunks_carry_sequence_numbers_and_offsets() {
    let features = parcels(4);
    let document = gml::gml32_collection(&refs(&features));
    let chunks = split(&document, one_feature_per_chunk());
    let seqs: Vec<u64> = chunks.iter().map(|c| c.seq).collect();
    assert_eq!(seqs, [0, 1, 2, 3], "chunks are numbered in order");
    let first_features: Vec<u64> = chunks.iter().map(|c| c.first_feature_seq).collect();
    assert_eq!(first_features, [0, 1, 2, 3]);
    assert!(
        chunks
            .windows(2)
            .all(|w| w[0].byte_offset < w[1].byte_offset),
        "byte offsets grow: {:?}",
        chunks.iter().map(|c| c.byte_offset).collect::<Vec<_>>()
    );
    assert!(chunks.iter().all(|c| c.source == xeibe_core::SourceId(0)));
}

#[test]
fn a_large_target_puts_every_feature_in_one_chunk() {
    let features = parcels(5);
    let document = gml::gml32_collection(&refs(&features));
    let chunks = split(&document, SplitterOptions::default());
    assert_eq!(chunks.len(), 1, "the default target holds this document");
    assert_eq!(feature_names(&chunks).len(), 5);
    assert_eq!(chunks[0].first_feature_seq, 0);
    assert_eq!(chunks[0].features, 5);
}

#[test]
fn a_single_feature_larger_than_the_target_becomes_its_own_chunk() {
    let big = "x".repeat(4096);
    let features: Vec<String> = (0..3)
        .map(|i| {
            gml::feature(
                "Parcel",
                &format!("p{i}"),
                &format!("<app:note>{big}</app:note>"),
            )
        })
        .collect();
    let document = gml::gml32_collection(&refs(&features));
    let chunks = split(
        &document,
        SplitterOptions {
            target_chunk_bytes: 512,
            ..SplitterOptions::default()
        },
    );
    assert_eq!(chunks.len(), 3);
    assert_eq!(feature_names(&chunks), ["Parcel"; 3]);
}

#[test]
fn a_layer_filter_skips_other_feature_types() {
    // Every read sets a filter; features of other layers never enter a chunk
    // (`docs/architecture.md`, "Layers").
    let members = [
        gml::feature("Road", "r1", "<app:name>A</app:name>"),
        gml::feature("Parcel", "p1", "<app:area>1</app:area>"),
        gml::feature("Road", "r2", "<app:name>B</app:name>"),
        gml::feature("Parcel", "p2", "<app:area>2</app:area>"),
    ];
    let document = gml::gml32_collection(&refs(&members));
    let options = SplitterOptions {
        layers: Some(vec![QName::new(Some(gml::APP), "Parcel")]),
        ..one_feature_per_chunk()
    };
    let chunks = split(&document, options);
    assert_eq!(feature_names(&chunks), ["Parcel", "Parcel"]);
    // Feature sequence numbers count the features of the read, so the second
    // Parcel is the second feature this read sees.
    assert_eq!(
        chunks
            .iter()
            .map(|c| c.first_feature_seq)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    // Features of other layers are not counted in a chunk either.
    assert_eq!(
        chunks.iter().map(|c| c.features).collect::<Vec<_>>(),
        [1, 1]
    );
}

#[test]
fn a_chunk_maps_its_features_back_to_the_stream() {
    // A chunk is its features without what was between them: the road and
    // the member wrappers are left out, and each feature's offset says where
    // it was. Readers of the chunk give locations in the stream.
    let members = [
        gml::feature("Parcel", "p1", "<app:area>1</app:area>"),
        gml::feature("Road", "r1", "<app:name>A</app:name>"),
        gml::feature("Parcel", "p2", "<app:area>2</app:area>"),
    ];
    let document = gml::gml32_collection(&refs(&members));
    let options = SplitterOptions {
        layers: Some(vec![QName::new(Some(gml::APP), "Parcel")]),
        ..SplitterOptions::default()
    };
    let chunks = split(&document, options);
    assert_eq!(chunks.len(), 1);
    let chunk = &chunks[0];
    let p2 = document.find(r#"<app:Parcel gml:id="p2""#).unwrap();
    let offsets: Vec<(usize, u64)> = chunk
        .feature_offsets
        .iter()
        .map(|offset| (offset.in_chunk, offset.in_stream))
        .collect();
    assert_eq!(
        offsets,
        [
            (0, document.find("<app:Parcel").unwrap() as u64),
            (members[0].len(), p2 as u64),
        ]
    );
    // The `area` of p2, in the chunk and in the stream.
    let in_chunk = members[0].len() + members[2].find("<app:area>").unwrap();
    assert_eq!(
        chunk.stream_offset(in_chunk),
        (p2 + members[2].find("<app:area>").unwrap()) as u64
    );

    let mut reader = xeibe_core::reader::GmlReader::for_chunk(chunk);
    let mut starts = Vec::new();
    loop {
        match reader.next_event().unwrap() {
            xeibe_core::reader::XmlEvent::Start { .. } => {
                starts.push(reader.stream_offset(reader.last_start_position()));
                reader.skip_element().unwrap();
            }
            xeibe_core::reader::XmlEvent::Eof => break,
            _ => {}
        }
    }
    assert_eq!(starts[1], p2 as u64);
}

#[test]
fn nested_features_are_not_members_of_the_collection() {
    // A feature inside a property is part of its parent feature, not a layer of
    // its own: only members of the collection are features here.
    let inner = gml::feature("Building", "b1", "<app:height>3</app:height>");
    let outer = gml::feature("Parcel", "p1", &format!("<app:has>{inner}</app:has>"));
    let document = gml::gml32_collection(&[&outer]);
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(feature_names(&chunks), ["Parcel"]);
}

#[test]
fn comments_cdata_and_attributes_do_not_confuse_the_splitter() {
    let member = gml::feature(
        "Parcel",
        "p1",
        r#"<app:note title="a &gt; b"><![CDATA[<gml:featureMember>]]></app:note>"#,
    );
    let document = gml::collection(
        ns::GML_32,
        "gml:featureMember",
        &[&member],
        "",
        "<!-- <gml:featureMember><app:Parcel/></gml:featureMember> -->\n",
    );
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(feature_names(&chunks), ["Parcel"]);
}

#[test]
fn a_feature_ends_at_its_own_end_tag() {
    // Inside a feature only tags named like it count; its end tag inside a
    // comment, CDATA or a processing instruction, or behind a longer name
    // or a `>` in an attribute value, does not end it.
    let body = concat!(
        r#"<app:note title="a > b">x</app:note>"#,
        "<!-- </app:Parcel> --><![CDATA[</app:Parcel>]]><?pi </app:Parcel>?>",
        "<app:ParcelPart><app:Parcel><app:Parcel/></app:Parcel></app:ParcelPart>",
        "<app:Parcel\n/><app:Parcel\tgml:id=\"n\" a='>'></app:Parcel >",
    );
    let first = gml::feature("Parcel", "p1", body);
    let second = gml::feature("Parcel", "p2", "");
    let document = gml::gml32_collection(&[&first, &second]);
    let chunks = split(&document, one_feature_per_chunk());
    let bytes: Vec<&[u8]> = chunks.iter().map(|chunk| &chunk.bytes[..]).collect();
    assert_eq!(bytes, [first.as_bytes(), second.as_bytes()]);
}

#[test]
fn chunks_inherit_namespaces_declared_on_ancestors_of_the_members() {
    // The prefix is declared on the container, not on the features.
    let document = concat!(
        r#"<?xml version="1.0"?>"#,
        r#"<gml:FeatureCollection xmlns:gml="http://www.opengis.net/gml/3.2">"#,
        r#"<gml:featureMembers xmlns:app="http://example.com/app">"#,
        r#"<app:Parcel gml:id="p1"/><app:Parcel gml:id="p2"/>"#,
        r#"</gml:featureMembers></gml:FeatureCollection>"#
    );
    let chunks = split(document, one_feature_per_chunk());
    assert_eq!(
        features(&chunks),
        vec![
            QName::new(Some(gml::APP), "Parcel"),
            QName::new(Some(gml::APP), "Parcel")
        ]
    );
}

#[test]
fn a_feature_as_the_document_root_is_a_one_feature_dataset() {
    let document = gml::single_feature_document("Parcel", "p1", "<app:area>1</app:area>");
    let options = SplitterOptions {
        allow_single_feature_root: true,
        ..one_feature_per_chunk()
    };
    assert_eq!(feature_names(&split(&document, options)), ["Parcel"]);
}

#[test]
fn an_indoorgml_root_is_the_one_feature_without_the_option() {
    // IndoorGML has no collection: `IndoorFeatures` is the feature, its
    // rooms and nodes are inside it (`docs/schema-inference.md`, "Nested
    // types").
    for core in ns::INDOORGML_CORE {
        let document = format!(
            r#"<core:IndoorFeatures xmlns:core="{core}" xmlns:gml="http://www.opengis.net/gml/3.2" gml:id="IF1">
<core:primalSpaceFeatures><core:PrimalSpaceFeatures gml:id="PS1">
<core:cellSpaceMember><core:CellSpace gml:id="C1"/></core:cellSpaceMember>
</core:PrimalSpaceFeatures></core:primalSpaceFeatures></core:IndoorFeatures>"#
        );
        let chunks = split(&document, one_feature_per_chunk());
        assert_eq!(feature_names(&chunks), ["IndoorFeatures"], "{core}");
    }
    // Any other feature as the root still needs the option.
    let document = gml::single_feature_document("Parcel", "p1", "<app:area>1</app:area>");
    let error = try_split(&document, one_feature_per_chunk()).expect_err("no features");
    assert!(matches!(error, Error::NoFeatures(_)), "got {error:?}");
}

#[test]
fn a_document_without_features_is_an_error() {
    // e.g. ISO metadata in a zip member (`docs/architecture.md`, "Zip archives").
    let document = concat!(
        r#"<gmd:MD_Metadata xmlns:gmd="http://www.isotc211.org/2005/gmd">"#,
        r#"<gmd:fileIdentifier/></gmd:MD_Metadata>"#
    );
    let options = SplitterOptions {
        allow_single_feature_root: false,
        ..SplitterOptions::default()
    };
    let error = try_split(document, options).expect_err("no features");
    assert!(matches!(error, Error::NoFeatures(_)), "got {error:?}");
}

#[test]
fn an_empty_collection_is_not_an_error() {
    // `resultType=hits` responses have a collection but no members.
    let document = gml::wfs20_collection(r#"numberMatched="42" numberReturned="0""#, &[]);
    let chunks = split(&document, SplitterOptions::default());
    assert!(feature_names(&chunks).is_empty());
}

#[test]
fn a_custom_member_rule_covers_application_collections() {
    let member = gml::feature("Parcel", "p1", "");
    let document = format!(
        r#"<app:Dataset xmlns:app="{}" xmlns:gml="{}"><app:contains>{member}</app:contains></app:Dataset>"#,
        gml::APP,
        ns::GML_32
    );
    let options = SplitterOptions {
        member_rules: vec![MemberRule::OnePerElement(QName::new(
            Some(gml::APP),
            "contains",
        ))],
        ..one_feature_per_chunk()
    };
    assert_eq!(feature_names(&split(&document, options)), ["Parcel"]);
}

#[test]
fn simple_features_profile_collections_are_found_by_default() {
    // OGC 10-100r3 §8.4.2: the application schema declares its own
    // collection, whose `featureMember` is in the schema's namespace.
    let document = format!(
        r#"<app:Dataset gml:id="c1" xmlns:app="{}" xmlns:gml="{}"><app:featureMember>{}</app:featureMember><app:featureMember>{}</app:featureMember></app:Dataset>"#,
        gml::APP,
        ns::GML_32,
        gml::feature("Parcel", "p1", ""),
        gml::feature("Building", "b1", "")
    );
    assert_eq!(
        feature_names(&split(&document, one_feature_per_chunk())),
        ["Parcel", "Building"]
    );
}

#[test]
fn a_feature_member_outside_the_root_namespace_or_deeper_is_not_a_member() {
    // Only a child of the root in the root's own namespace is a profile
    // member. Elsewhere `featureMember` is an ordinary element, and a
    // document with no member has no features.
    let other_namespace = format!(
        r#"<app:Dataset xmlns:app="{}" xmlns:other="http://example.com/other" xmlns:gml="{}"><other:featureMember>{}</other:featureMember></app:Dataset>"#,
        gml::APP,
        ns::GML_32,
        gml::feature("Parcel", "p1", "")
    );
    let deeper = format!(
        r#"<app:Dataset xmlns:app="{}" xmlns:gml="{}"><app:part><app:featureMember>{}</app:featureMember></app:part></app:Dataset>"#,
        gml::APP,
        ns::GML_32,
        gml::feature("Parcel", "p1", "")
    );
    for document in [other_namespace, deeper] {
        let error = try_split(&document, one_feature_per_chunk()).expect_err("no members");
        assert!(matches!(error, Error::NoFeatures(_)), "got {error:?}");
    }
}

/// A collection envelope in `srs`, as the `boundedBy` element `element`
/// (`gml:boundedBy`, or `wfs:boundedBy` in WFS 2.0).
fn bounded_by(element: &str, srs: &str) -> String {
    format!(
        r#"<{element}><gml:Envelope srsName="{srs}"><gml:lowerCorner>0 0</gml:lowerCorner><gml:upperCorner>1 1</gml:upperCorner></gml:Envelope></{element}>"#
    )
}

/// The `boundedBy` a chunk's features inherit, as text.
fn chunk_bounded_by(chunk: &xeibe_core::FeatureChunk) -> Option<String> {
    chunk
        .collection_bounded_by
        .as_ref()
        .map(|raw| String::from_utf8(raw.bytes.to_vec()).expect("UTF-8"))
}

#[test]
fn chunks_carry_the_collection_bounded_by() {
    // The collection's `boundedBy` is kept as written, for its features to
    // inherit the srsName (`docs/geometry.md`, "srsName inheritance").
    let features = parcels(2);
    let envelope = bounded_by("gml:boundedBy", "EPSG:2180");
    let document = gml::collection(
        ns::GML_32,
        "gml:featureMember",
        &refs(&features),
        "",
        &envelope,
    );
    let chunks = split(&document, one_feature_per_chunk());
    assert_eq!(
        feature_names(&chunks),
        ["Parcel", "Parcel"],
        "the boundedBy is not a feature"
    );
    for chunk in &chunks {
        assert_eq!(chunk_bounded_by(chunk).as_deref(), Some(envelope.as_str()));
        let raw = chunk.collection_bounded_by.as_ref().expect("a boundedBy");
        assert_eq!(raw.namespaces.resolve_prefix(Some("gml")), Some(ns::GML_32));
        assert_eq!(
            &document.as_bytes()[raw.byte_offset as usize..][..raw.bytes.len()],
            &raw.bytes[..]
        );
    }

    let plain = split(
        &gml::gml32_collection(&refs(&features)),
        SplitterOptions::default(),
    );
    assert!(
        plain
            .iter()
            .all(|chunk| chunk.collection_bounded_by.is_none())
    );
}

#[test]
fn nested_collections_hand_down_their_own_bounded_by() {
    // WFS 2.0 with several queries: an inner collection per query. Features
    // take the innermost envelope, and a chunk never spans two of them.
    let inner = |envelope: &str, ids: &[&str]| {
        let members: String = ids
            .iter()
            .map(|id| {
                format!(
                    "<wfs:member>{}</wfs:member>",
                    gml::feature("Parcel", id, "")
                )
            })
            .collect();
        format!("<wfs:FeatureCollection>{envelope}{members}</wfs:FeatureCollection>")
    };
    let document = gml::wfs20_collection(
        "",
        &[
            &inner(&bounded_by("wfs:boundedBy", "EPSG:2180"), &["p1", "p2"]),
            &inner("", &["p3"]),
        ],
    )
    .replacen(
        "<wfs:member>",
        &format!("{}<wfs:member>", bounded_by("wfs:boundedBy", "EPSG:4326")),
        1,
    );
    let chunks = split(&document, SplitterOptions::default());
    let per_chunk: Vec<(usize, Option<String>)> = chunks
        .iter()
        .map(|chunk| {
            (
                features(std::slice::from_ref(chunk)).len(),
                chunk_bounded_by(chunk),
            )
        })
        .collect();
    assert_eq!(
        per_chunk,
        [
            (2, Some(bounded_by("wfs:boundedBy", "EPSG:2180"))),
            (1, Some(bounded_by("wfs:boundedBy", "EPSG:4326")))
        ]
    );
}

#[test]
fn the_bounded_by_of_a_feature_root_stays_the_feature_s_own() {
    let envelope = bounded_by("gml:boundedBy", "EPSG:2180");
    let document =
        gml::single_feature_document("Parcel", "p1", &format!("{envelope}<app:area>1</app:area>"));
    let options = SplitterOptions {
        allow_single_feature_root: true,
        ..SplitterOptions::default()
    };
    let chunks = split(&document, options);
    assert_eq!(feature_names(&chunks), ["Parcel"]);
    assert!(
        chunks[0].collection_bounded_by.is_none(),
        "a property of the feature, not a collection's"
    );
    assert!(String::from_utf8_lossy(&chunks[0].bytes).contains(&envelope));
}

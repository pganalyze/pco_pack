#[derive(Clone)]
pub struct MetricRecord {
    id: i64,
    metrics: HashMap<String, f64>,
}
const _: () = {
    #[allow(unused)]
    use pco_pack::anyhow::Context;
    use pco_pack::serde::Serialize;
    /// Intermediate compressed form for [MetricRecord] with metadata fields
    /// (index, timestamp bounds) uncompressed and payload columns
    /// stored as compressed ByteBuf. One instance per logical group.
    #[derive(
        pco_pack::serde::Serialize,
        pco_pack::serde::Deserialize,
        Default,
        Clone,
        PartialEq
    )]
    #[serde(crate = "pco_pack::serde")]
    pub struct Chunk {
        /// Actual rows written into this chunk. Unrelated to the `chunk_size` derive
        /// attribute, which only caps rows per chunk through the `CHUNK_SIZE` constant.
        #[serde(default)]
        pub chunk_size: u32,
        #[serde(default)]
        pub id: pco_pack::serde_bytes::ByteBuf,
        #[serde(default)]
        pub metrics: pco_pack::serde_bytes::ByteBuf,
    }
    #[derive(Clone, Default)]
    pub struct Reader {
        pub id: pco_pack::LazyReader<i64>,
        pub metrics: pco_pack::LazyReader<HashMap<String, f64>>,
    }
    #[derive(Default)]
    pub struct Writer {
        pub id: Vec<i64>,
        pub metrics: Vec<HashMap<String, f64>>,
    }
    /// Typed view over one chunk's decompressed columns, with one accessor per field.
    /// Fields outside the loaded projection return `Default`, matching `filter` semantics.
    /// Rows are read in ascending order only, mirroring the forward-only `PcoSerde::get`.
    /// Chunk bounds (`start_at`/`end_at`) have no accessors; they reach consumers only
    /// through `hydrate` rows, never through `fold!` projections.
    pub struct Columns<'a> {
        reader: &'a mut Reader,
    }
    impl Columns<'_> {
        pub fn id(&mut self, row: usize) -> pco_pack::anyhow::Result<i64> {
            self.reader.id.pop_inner(row)
        }
        pub fn metrics(
            &mut self,
            row: usize,
        ) -> pco_pack::anyhow::Result<HashMap<String, f64>> {
            self.reader.metrics.pop_inner(row)
        }
    }
    /// Typed filter struct for [`#name`].
    #[derive(Clone, Default, Debug, pco_pack::serde::Deserialize)]
    #[serde(crate = "pco_pack::serde", deny_unknown_fields)]
    pub struct Filter {
        pub id: Option<pco_pack::I64Filter>,
        #[serde(flatten)]
        others: pco_pack::serde_json::Map<String, pco_pack::serde_json::Value>,
    }
    impl Filter {
        /// Create a new filter with the specified index and timestamp constraints.
        /// Additional fields can be set via `Index<&str>` access on the returned instance.
        pub fn new() -> Self {
            Self { ..Default::default() }
        }
        /// Get a filter value for an arbitrary field (e.g., nested fields).
        pub fn get(&self, field: &str) -> Option<&pco_pack::serde_json::Value> {
            self.others.get(field)
        }
        /// Set a filter value for an arbitrary field.
        pub fn set(&mut self, field: &str, value: pco_pack::serde_json::Value) {
            self.others.insert(field.to_string(), value);
        }
    }
    impl std::ops::Index<&str> for Filter {
        type Output = pco_pack::serde_json::Value;
        fn index(&self, field: &str) -> &Self::Output {
            self.others.get(field).unwrap_or(&pco_pack::serde_json::Value::Null)
        }
    }
    impl std::ops::IndexMut<&str> for Filter {
        fn index_mut(&mut self, field: &str) -> &mut Self::Output {
            self.others
                .entry(field.to_string())
                .or_insert(pco_pack::serde_json::Value::Null)
        }
    }
    impl TryFrom<Filter> for pco_pack::serde_json::Value {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: Filter) -> Result<Self, Self::Error> {
            let mut map = pco_pack::serde_json::Map::new();
            if let Some(ref v) = value.id {
                map.insert("id".to_string(), pco_pack::serde_json::to_value(v)?);
            }
            for (k, v) in &value.others {
                map.insert(k.clone(), v.clone());
            }
            Ok(pco_pack::serde_json::Value::Object(map))
        }
    }
    impl TryFrom<pco_pack::serde_json::Value> for Filter {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: pco_pack::serde_json::Value) -> Result<Self, Self::Error> {
            Ok(pco_pack::serde_json::from_value(value)?)
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoSerde for MetricRecord {
        type Writer = Writer;
        type Reader = Reader;
        const CHEAP_TO_CLONE: bool = <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE
            && <HashMap<String, f64> as pco_pack::PcoSerde>::CHEAP_TO_CLONE;
        fn type_desc() -> pco_pack::TypeDesc {
            pco_pack::TypeDesc::struct_desc(
                "MetricRecord",
                ::std::vec![
                    pco_pack::TypeField::new("id", < i64 as pco_pack::PcoSerde >
                    ::type_desc()), pco_pack::TypeField::new("metrics", < HashMap <
                    String, f64 > as pco_pack::PcoSerde > ::type_desc())
                ],
            )
        }
        fn write(
            data: Vec<Self>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<HashMap<String, f64>> = Vec::new();
                let mut colr_metrics: Vec<&HashMap<String, f64>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <HashMap<String, f64> as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <HashMap<
                    String,
                    f64,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn write_borrowed(
            data: &[&Self],
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<HashMap<String, f64>> = Vec::new();
                let mut colr_metrics: Vec<&HashMap<String, f64>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <HashMap<String, f64> as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <HashMap<
                    String,
                    f64,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn read(
            src: &mut std::io::Cursor<&[u8]>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Self::Reader> {
            let buf: &[u8] = src.get_ref();
            let pos = src.position() as usize;
            if pos + 8 > buf.len() {
                return Err(
                    pco_pack::anyhow::anyhow!("invalid data: expected length prefix"),
                );
            }
            let bl = {
                let mut bl_buf = [0u8; 8];
                bl_buf.copy_from_slice(&buf[pos..pos + 8]);
                u64::from_le_bytes(bl_buf) as usize
            };
            src.set_position(pos as u64 + 8);
            if bl == 0 {
                return Err(pco_pack::anyhow::anyhow!("invalid data: zero length"));
            }
            let data_start = src.position() as usize;
            if data_start + bl > buf.len() {
                return Err(pco_pack::anyhow::anyhow!("invalid data: truncated chunk"));
            }
            let mp = buf[data_start..data_start + bl].to_vec();
            src.set_position((data_start + bl) as u64);
            let rec: Chunk = match pco_pack::rmp_serde::from_slice(&mp) {
                Ok(r) => r,
                Err(e) => {
                    return Err(
                        pco_pack::anyhow::anyhow!("failed to deserialize chunk: {}", e),
                    );
                }
            };
            Ok(Reader {
                id: pco_pack::LazyReader::new(
                    rec.id.into_vec(),
                    2u32,
                    Default::default(),
                ),
                metrics: pco_pack::LazyReader::new(
                    rec.metrics.into_vec(),
                    2u32,
                    Default::default(),
                ),
            })
        }
        fn reader_len(reader: &mut Self::Reader) -> pco_pack::anyhow::Result<usize> {
            row_count(reader)
        }
        fn get(
            reader: &mut Self::Reader,
            index: usize,
        ) -> pco_pack::anyhow::Result<Option<Self>> {
            let row_count = row_count(reader)?;
            if index < row_count {
                expand_row(reader, index).map(Some)
            } else {
                Ok(None)
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoFilter for MetricRecord {
        fn filter_bulk(
            reader: &mut Self::Reader,
            field: usize,
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            if field == 0usize {
                return reader.id.filter_in_group(filter, matches);
            }
            if field == 1usize {
                return reader.metrics.filter_in_group(filter, matches);
            }
            unreachable!("filter_bulk called for unknown field index {}", field);
        }
        fn filter_nested(
            reader: &mut Self::Reader,
            path: &[usize],
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            match path[0] {
                0usize => reader.id.filter_nested(&path[1..], filter, matches),
                1usize => reader.metrics.filter_nested(&path[1..], filter, matches),
                _ => unreachable!("filter_nested called with invalid path {:?}", path),
            }
        }
        fn filter_match(_value: &Self, _filter: &pco_pack::Filter) -> bool {
            false
        }
        fn resolve_filter(
            path: &str,
            json: &pco_pack::serde_json::Value,
        ) -> pco_pack::anyhow::Result<pco_pack::ResolvedFilter> {
            let (root, remainder) = match path.split_once('.') {
                Some((head, tail)) => (head, Some(tail)),
                None => (path, None),
            };
            match root {
                "" => {
                    if remainder.is_some() {
                        return Err(
                            pco_pack::anyhow::anyhow!(
                                "Empty field name cannot have a nested path"
                            ),
                        );
                    }
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0;
                    } else {
                        filter.path.insert(0, 0);
                    }
                    Ok(filter)
                }
                "id" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0usize;
                    } else {
                        filter.path.insert(0, 0usize);
                    }
                    Ok(filter)
                }
                "metrics" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoFilter>::resolve_filter(sub_path, json)?;
                    if sub_path.is_empty() {
                        filter.path[0] = 1usize;
                    } else {
                        filter.path.insert(0, 1usize);
                    }
                    Ok(filter)
                }
                _ => {
                    Err(
                        pco_pack::anyhow::anyhow!(
                            "Field path segment '{}' does not exist in schema definition",
                            root
                        ),
                    )
                }
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoPack for MetricRecord {
        type Reader = Reader;
        type Chunk = Chunk;
        type Filter = Filter;
        type Columns<'a> = Columns<'a>;
        fn hydrate(
            columns: &mut Self::Columns<'_>,
            row: usize,
        ) -> pco_pack::anyhow::Result<Self> {
            expand_row(columns.reader, row)
        }
        fn columns(
            reader: &mut <Self as pco_pack::PcoSerde>::Reader,
        ) -> Self::Columns<'_> {
            Columns { reader }
        }
        fn fold_value<C>(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<Self>,
        {
            let mut base: Vec<&str> = fields.to_vec();
            base.extend_from_slice(<C as pco_pack::Consumer<Self>>::FIELDS);
            let fields = <MetricRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                &base,
            )?;
            let plan = <MetricRecord as pco_pack::PcoFilter>::resolve_query(query)?;
            Self::Chunk::validate_projection(&fields)?;
            let mut order: Vec<usize> = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            for c in chunks {
                c.fold_chunk(&plan, &fields, &mut order, &mut matches, consumer)?;
            }
            Ok(())
        }
        fn write(data: Vec<Self>) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut result: Vec<Chunk> = Vec::new();
            for (_key, indices) in groups {
                for group_indices in indices.chunks(MetricRecord::CHUNK_SIZE) {
                    let mut col_id: Vec<i64> = Vec::new();
                    let mut colr_id: Vec<&i64> = Vec::new();
                    let mut col_metrics: Vec<HashMap<String, f64>> = Vec::new();
                    let mut colr_metrics: Vec<&HashMap<String, f64>> = Vec::new();
                    for &idx in group_indices {
                        let rec = &data[idx];
                        if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_id.push(rec.id);
                        } else {
                            colr_id.push(&rec.id);
                        }
                        if <HashMap<String, f64> as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_metrics.push(rec.metrics.clone());
                        } else {
                            colr_metrics.push(&rec.metrics);
                        }
                    }
                    let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <i64 as pco_pack::PcoSerde>::write(
                            col_id,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <i64 as pco_pack::PcoSerde>::write_borrowed(
                            &colr_id,
                            2u32,
                            Default::default(),
                        )?
                    };
                    let cb_metrics = if <HashMap<
                        String,
                        f64,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <HashMap<
                            String,
                            f64,
                        > as pco_pack::PcoSerde>::write(
                            col_metrics,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <HashMap<
                            String,
                            f64,
                        > as pco_pack::PcoSerde>::write_borrowed(
                            &colr_metrics,
                            2u32,
                            Default::default(),
                        )?
                    };
                    debug_assert!(
                        ! group_indices.is_empty(),
                        "zero-row groups never reach the chunk writer"
                    );
                    let __pco_rows = group_indices.len();
                    debug_assert!(
                        __pco_rows <= u32::MAX as usize,
                        "chunk rows must fit the u32 chunk_size field"
                    );
                    let rec = Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    };
                    result.push(rec);
                }
            }
            Ok(result)
        }
        fn read(chunks: Vec<Self::Chunk>) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.expand()?);
            }
            Ok(result)
        }
        fn to_bytes(chunks: &[Self::Chunk]) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut ser = pco_pack::rmp_serde::Serializer::new(&mut out)
                .with_struct_map();
            pco_pack::serde::Serialize::serialize(chunks, &mut ser)?;
            Ok(out)
        }
        fn from_bytes(bytes: &[u8]) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            Ok(pco_pack::rmp_serde::from_slice(bytes)?)
        }
        fn filter_value(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.filter(query, fields)?);
            }
            Ok(result)
        }
        fn resolve_fields(
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<&'static str>> {
            let known: &[&str] = &["id", "metrics"];
            let query_fields: Vec<String> = match query {
                pco_pack::serde_json::Value::Object(map) => {
                    map.keys()
                        .map(|k| {
                            k
                                .split_once('.')
                                .map(|(top, _)| top.to_string())
                                .unwrap_or(k.clone())
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            for field in &query_fields {
                if !known.contains(&field.as_str()) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            let mut all_fields = Vec::new();
            if fields.is_empty() {
                all_fields.extend(known);
            } else {
                for &k in known {
                    if fields.contains(&k)
                        || query_fields.iter().any(|q| q.as_str() == k)
                    {
                        all_fields.push(k);
                    }
                }
            }
            Ok(all_fields)
        }
    }
    #[inline]
    fn row_count(g: &mut Reader) -> pco_pack::anyhow::Result<usize> {
        let mut count = 0usize;
        if count == 0 {
            match g.id.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        if count == 0 {
            match g.metrics.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        Ok(count)
    }
    #[inline]
    fn expand_row(g: &mut Reader, row: usize) -> pco_pack::anyhow::Result<MetricRecord> {
        Ok(MetricRecord {
            id: g.id.pop_inner(row)?,
            metrics: g.metrics.pop_inner(row)?,
        })
    }
    impl Chunk {
        fn compute_row_count(
            reader: &mut Reader,
            fields: &[&str],
            chunk_size: u32,
        ) -> pco_pack::anyhow::Result<usize> {
            let has_loaded_payload = fields.contains(&"id")
                || fields.contains(&"metrics") || false;
            if !has_loaded_payload && false {
                return Ok(1);
            }
            if chunk_size > 0 {
                return Ok(chunk_size as usize);
            }
            let mut count = 0usize;
            if count == 0 && fields.contains(&"id") {
                let r = reader.id.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            if count == 0 && fields.contains(&"metrics") {
                let r = reader.metrics.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            let count = count;
            if count == 0 {
                return Err(
                    pco_pack::anyhow::anyhow!(
                        "Chunk has no row data and no index fields"
                    ),
                );
            }
            Ok(count)
        }
        /// Decompresses all payload columns and reconstructs the original rows.
        pub fn expand(self) -> pco_pack::anyhow::Result<Vec<MetricRecord>> {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(self.id.into_vec(), 2u32, Default::default()),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, f64>,
                >>::new(self.metrics.into_vec(), 2u32, Default::default()),
            };
            let loaded_fields: &[&str] = &["id", "metrics"];
            let row_count = Self::compute_row_count(
                &mut reader,
                loaded_fields,
                self.chunk_size,
            )?;
            let mask = pco_pack::FilterMask::ones(row_count);
            let count = row_count;
            let mut results: Vec<MetricRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<HashMap<String, f64>> = Vec::with_capacity(count);
            reader
                .id
                .gather_into(&mask, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&mask, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(MetricRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Filters rows from compressed form using a JSON query.
        pub fn filter(
            &self,
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<MetricRecord>> {
            let fields = <MetricRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                fields,
            )?;
            let execution_plan = <MetricRecord as pco_pack::PcoFilter>::resolve_query(
                query,
            )?;
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, f64>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                &fields,
                self.chunk_size,
            )?;
            let mut matches = pco_pack::FilterMask::ones(row_count);
            let mut plan: Vec<usize> = (0..execution_plan.len()).collect();
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            plan.sort_by_key(|&i| sizes[execution_plan[i].path[0]]);
            for i in plan {
                <MetricRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &execution_plan[i].path,
                    &execution_plan[i].filter,
                    &mut matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(Vec::new());
                }
            }
            let count = matches.count_ones();
            let mut results: Vec<MetricRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<HashMap<String, f64>> = Vec::with_capacity(count);
            reader
                .id
                .gather_into(&matches, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&matches, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(MetricRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Validates a projection: an unloaded payload column reads back as
        /// `Default`, so an unresolved or misspelled field name must not silently
        /// become zeroed values.
        pub fn validate_projection(fields: &[&str]) -> pco_pack::anyhow::Result<()> {
            let known: &[&str] = &["id", "metrics"];
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            Ok(())
        }
        /// Streams this chunk's matching rows into a consumer, mirroring `filter`
        /// but never materializing a row vector or a full row struct. `plan` and
        /// `fields` are the outputs of `PcoFilter::resolve_query` and
        /// `PcoPack::resolve_fields`; direct callers use this one-shot path, while
        /// `for_each` resolves once per stream and reuses scratch buffers via
        /// `fold_chunk`.
        pub fn fold_into<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<MetricRecord>,
        {
            Self::validate_projection(fields)?;
            let mut order = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            self.fold_chunk(plan, fields, &mut order, &mut matches, consumer)
        }
        /// Per-chunk streaming body. `order` and `matches` are stream-scope scratch
        /// reused across chunks: the filter order depends on this chunk's column sizes,
        /// so it is re-sorted here, but neither needs a fresh allocation.
        pub fn fold_chunk<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            order: &mut Vec<usize>,
            matches: &mut pco_pack::FilterMask,
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<MetricRecord>,
        {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, f64>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                fields,
                self.chunk_size,
            )?;
            if plan.is_empty() {
                let mut columns = Columns { reader: &mut reader };
                for row_index in 0..row_count {
                    consumer.consume(&mut columns, row_index)?;
                }
                return Ok(());
            }
            matches.reset_ones(row_count);
            order.clear();
            order.extend(0..plan.len());
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            order.sort_by_key(|&i| sizes[plan[i].path[0]]);
            for &i in order.iter() {
                <MetricRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &plan[i].path,
                    &plan[i].filter,
                    matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(());
                }
            }
            let mut columns = Columns { reader: &mut reader };
            matches
                .for_each_set_row(row_count, |row| consumer.consume(&mut columns, row))
        }
    }
};
#[derive(Clone)]
pub struct MapTupleRecord {
    id: i64,
    metrics: HashMap<String, (f64, i32)>,
}
const _: () = {
    #[allow(unused)]
    use pco_pack::anyhow::Context;
    use pco_pack::serde::Serialize;
    /// Intermediate compressed form for [MapTupleRecord] with metadata fields
    /// (index, timestamp bounds) uncompressed and payload columns
    /// stored as compressed ByteBuf. One instance per logical group.
    #[derive(
        pco_pack::serde::Serialize,
        pco_pack::serde::Deserialize,
        Default,
        Clone,
        PartialEq
    )]
    #[serde(crate = "pco_pack::serde")]
    pub struct Chunk {
        /// Actual rows written into this chunk. Unrelated to the `chunk_size` derive
        /// attribute, which only caps rows per chunk through the `CHUNK_SIZE` constant.
        #[serde(default)]
        pub chunk_size: u32,
        #[serde(default)]
        pub id: pco_pack::serde_bytes::ByteBuf,
        #[serde(default)]
        pub metrics: pco_pack::serde_bytes::ByteBuf,
    }
    #[derive(Clone, Default)]
    pub struct Reader {
        pub id: pco_pack::LazyReader<i64>,
        pub metrics: pco_pack::LazyReader<HashMap<String, (f64, i32)>>,
    }
    #[derive(Default)]
    pub struct Writer {
        pub id: Vec<i64>,
        pub metrics: Vec<HashMap<String, (f64, i32)>>,
    }
    /// Typed view over one chunk's decompressed columns, with one accessor per field.
    /// Fields outside the loaded projection return `Default`, matching `filter` semantics.
    /// Rows are read in ascending order only, mirroring the forward-only `PcoSerde::get`.
    /// Chunk bounds (`start_at`/`end_at`) have no accessors; they reach consumers only
    /// through `hydrate` rows, never through `fold!` projections.
    pub struct Columns<'a> {
        reader: &'a mut Reader,
    }
    impl Columns<'_> {
        pub fn id(&mut self, row: usize) -> pco_pack::anyhow::Result<i64> {
            self.reader.id.pop_inner(row)
        }
        pub fn metrics(
            &mut self,
            row: usize,
        ) -> pco_pack::anyhow::Result<HashMap<String, (f64, i32)>> {
            self.reader.metrics.pop_inner(row)
        }
    }
    /// Typed filter struct for [`#name`].
    #[derive(Clone, Default, Debug, pco_pack::serde::Deserialize)]
    #[serde(crate = "pco_pack::serde", deny_unknown_fields)]
    pub struct Filter {
        pub id: Option<pco_pack::I64Filter>,
        #[serde(flatten)]
        others: pco_pack::serde_json::Map<String, pco_pack::serde_json::Value>,
    }
    impl Filter {
        /// Create a new filter with the specified index and timestamp constraints.
        /// Additional fields can be set via `Index<&str>` access on the returned instance.
        pub fn new() -> Self {
            Self { ..Default::default() }
        }
        /// Get a filter value for an arbitrary field (e.g., nested fields).
        pub fn get(&self, field: &str) -> Option<&pco_pack::serde_json::Value> {
            self.others.get(field)
        }
        /// Set a filter value for an arbitrary field.
        pub fn set(&mut self, field: &str, value: pco_pack::serde_json::Value) {
            self.others.insert(field.to_string(), value);
        }
    }
    impl std::ops::Index<&str> for Filter {
        type Output = pco_pack::serde_json::Value;
        fn index(&self, field: &str) -> &Self::Output {
            self.others.get(field).unwrap_or(&pco_pack::serde_json::Value::Null)
        }
    }
    impl std::ops::IndexMut<&str> for Filter {
        fn index_mut(&mut self, field: &str) -> &mut Self::Output {
            self.others
                .entry(field.to_string())
                .or_insert(pco_pack::serde_json::Value::Null)
        }
    }
    impl TryFrom<Filter> for pco_pack::serde_json::Value {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: Filter) -> Result<Self, Self::Error> {
            let mut map = pco_pack::serde_json::Map::new();
            if let Some(ref v) = value.id {
                map.insert("id".to_string(), pco_pack::serde_json::to_value(v)?);
            }
            for (k, v) in &value.others {
                map.insert(k.clone(), v.clone());
            }
            Ok(pco_pack::serde_json::Value::Object(map))
        }
    }
    impl TryFrom<pco_pack::serde_json::Value> for Filter {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: pco_pack::serde_json::Value) -> Result<Self, Self::Error> {
            Ok(pco_pack::serde_json::from_value(value)?)
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoSerde for MapTupleRecord {
        type Writer = Writer;
        type Reader = Reader;
        const CHEAP_TO_CLONE: bool = <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE
            && <HashMap<String, (f64, i32)> as pco_pack::PcoSerde>::CHEAP_TO_CLONE;
        fn type_desc() -> pco_pack::TypeDesc {
            pco_pack::TypeDesc::struct_desc(
                "MapTupleRecord",
                ::std::vec![
                    pco_pack::TypeField::new("id", < i64 as pco_pack::PcoSerde >
                    ::type_desc()), pco_pack::TypeField::new("metrics", < HashMap <
                    String, (f64, i32) > as pco_pack::PcoSerde > ::type_desc())
                ],
            )
        }
        fn write(
            data: Vec<Self>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<HashMap<String, (f64, i32)>> = Vec::new();
                let mut colr_metrics: Vec<&HashMap<String, (f64, i32)>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <HashMap<
                    String,
                    (f64, i32),
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn write_borrowed(
            data: &[&Self],
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<HashMap<String, (f64, i32)>> = Vec::new();
                let mut colr_metrics: Vec<&HashMap<String, (f64, i32)>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <HashMap<
                    String,
                    (f64, i32),
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn read(
            src: &mut std::io::Cursor<&[u8]>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Self::Reader> {
            let buf: &[u8] = src.get_ref();
            let pos = src.position() as usize;
            if pos + 8 > buf.len() {
                return Err(
                    pco_pack::anyhow::anyhow!("invalid data: expected length prefix"),
                );
            }
            let bl = {
                let mut bl_buf = [0u8; 8];
                bl_buf.copy_from_slice(&buf[pos..pos + 8]);
                u64::from_le_bytes(bl_buf) as usize
            };
            src.set_position(pos as u64 + 8);
            if bl == 0 {
                return Err(pco_pack::anyhow::anyhow!("invalid data: zero length"));
            }
            let data_start = src.position() as usize;
            if data_start + bl > buf.len() {
                return Err(pco_pack::anyhow::anyhow!("invalid data: truncated chunk"));
            }
            let mp = buf[data_start..data_start + bl].to_vec();
            src.set_position((data_start + bl) as u64);
            let rec: Chunk = match pco_pack::rmp_serde::from_slice(&mp) {
                Ok(r) => r,
                Err(e) => {
                    return Err(
                        pco_pack::anyhow::anyhow!("failed to deserialize chunk: {}", e),
                    );
                }
            };
            Ok(Reader {
                id: pco_pack::LazyReader::new(
                    rec.id.into_vec(),
                    2u32,
                    Default::default(),
                ),
                metrics: pco_pack::LazyReader::new(
                    rec.metrics.into_vec(),
                    2u32,
                    Default::default(),
                ),
            })
        }
        fn reader_len(reader: &mut Self::Reader) -> pco_pack::anyhow::Result<usize> {
            row_count(reader)
        }
        fn get(
            reader: &mut Self::Reader,
            index: usize,
        ) -> pco_pack::anyhow::Result<Option<Self>> {
            let row_count = row_count(reader)?;
            if index < row_count {
                expand_row(reader, index).map(Some)
            } else {
                Ok(None)
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoFilter for MapTupleRecord {
        fn filter_bulk(
            reader: &mut Self::Reader,
            field: usize,
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            if field == 0usize {
                return reader.id.filter_in_group(filter, matches);
            }
            if field == 1usize {
                return reader.metrics.filter_in_group(filter, matches);
            }
            unreachable!("filter_bulk called for unknown field index {}", field);
        }
        fn filter_nested(
            reader: &mut Self::Reader,
            path: &[usize],
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            match path[0] {
                0usize => reader.id.filter_nested(&path[1..], filter, matches),
                1usize => reader.metrics.filter_nested(&path[1..], filter, matches),
                _ => unreachable!("filter_nested called with invalid path {:?}", path),
            }
        }
        fn filter_match(_value: &Self, _filter: &pco_pack::Filter) -> bool {
            false
        }
        fn resolve_filter(
            path: &str,
            json: &pco_pack::serde_json::Value,
        ) -> pco_pack::anyhow::Result<pco_pack::ResolvedFilter> {
            let (root, remainder) = match path.split_once('.') {
                Some((head, tail)) => (head, Some(tail)),
                None => (path, None),
            };
            match root {
                "" => {
                    if remainder.is_some() {
                        return Err(
                            pco_pack::anyhow::anyhow!(
                                "Empty field name cannot have a nested path"
                            ),
                        );
                    }
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0;
                    } else {
                        filter.path.insert(0, 0);
                    }
                    Ok(filter)
                }
                "id" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0usize;
                    } else {
                        filter.path.insert(0, 0usize);
                    }
                    Ok(filter)
                }
                "metrics" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoFilter>::resolve_filter(sub_path, json)?;
                    if sub_path.is_empty() {
                        filter.path[0] = 1usize;
                    } else {
                        filter.path.insert(0, 1usize);
                    }
                    Ok(filter)
                }
                _ => {
                    Err(
                        pco_pack::anyhow::anyhow!(
                            "Field path segment '{}' does not exist in schema definition",
                            root
                        ),
                    )
                }
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoPack for MapTupleRecord {
        type Reader = Reader;
        type Chunk = Chunk;
        type Filter = Filter;
        type Columns<'a> = Columns<'a>;
        fn hydrate(
            columns: &mut Self::Columns<'_>,
            row: usize,
        ) -> pco_pack::anyhow::Result<Self> {
            expand_row(columns.reader, row)
        }
        fn columns(
            reader: &mut <Self as pco_pack::PcoSerde>::Reader,
        ) -> Self::Columns<'_> {
            Columns { reader }
        }
        fn fold_value<C>(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<Self>,
        {
            let mut base: Vec<&str> = fields.to_vec();
            base.extend_from_slice(<C as pco_pack::Consumer<Self>>::FIELDS);
            let fields = <MapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                &base,
            )?;
            let plan = <MapTupleRecord as pco_pack::PcoFilter>::resolve_query(query)?;
            Self::Chunk::validate_projection(&fields)?;
            let mut order: Vec<usize> = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            for c in chunks {
                c.fold_chunk(&plan, &fields, &mut order, &mut matches, consumer)?;
            }
            Ok(())
        }
        fn write(data: Vec<Self>) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut result: Vec<Chunk> = Vec::new();
            for (_key, indices) in groups {
                for group_indices in indices.chunks(MapTupleRecord::CHUNK_SIZE) {
                    let mut col_id: Vec<i64> = Vec::new();
                    let mut colr_id: Vec<&i64> = Vec::new();
                    let mut col_metrics: Vec<HashMap<String, (f64, i32)>> = Vec::new();
                    let mut colr_metrics: Vec<&HashMap<String, (f64, i32)>> = Vec::new();
                    for &idx in group_indices {
                        let rec = &data[idx];
                        if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_id.push(rec.id);
                        } else {
                            colr_id.push(&rec.id);
                        }
                        if <HashMap<
                            String,
                            (f64, i32),
                        > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_metrics.push(rec.metrics.clone());
                        } else {
                            colr_metrics.push(&rec.metrics);
                        }
                    }
                    let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <i64 as pco_pack::PcoSerde>::write(
                            col_id,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <i64 as pco_pack::PcoSerde>::write_borrowed(
                            &colr_id,
                            2u32,
                            Default::default(),
                        )?
                    };
                    let cb_metrics = if <HashMap<
                        String,
                        (f64, i32),
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <HashMap<
                            String,
                            (f64, i32),
                        > as pco_pack::PcoSerde>::write(
                            col_metrics,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <HashMap<
                            String,
                            (f64, i32),
                        > as pco_pack::PcoSerde>::write_borrowed(
                            &colr_metrics,
                            2u32,
                            Default::default(),
                        )?
                    };
                    debug_assert!(
                        ! group_indices.is_empty(),
                        "zero-row groups never reach the chunk writer"
                    );
                    let __pco_rows = group_indices.len();
                    debug_assert!(
                        __pco_rows <= u32::MAX as usize,
                        "chunk rows must fit the u32 chunk_size field"
                    );
                    let rec = Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    };
                    result.push(rec);
                }
            }
            Ok(result)
        }
        fn read(chunks: Vec<Self::Chunk>) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.expand()?);
            }
            Ok(result)
        }
        fn to_bytes(chunks: &[Self::Chunk]) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut ser = pco_pack::rmp_serde::Serializer::new(&mut out)
                .with_struct_map();
            pco_pack::serde::Serialize::serialize(chunks, &mut ser)?;
            Ok(out)
        }
        fn from_bytes(bytes: &[u8]) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            Ok(pco_pack::rmp_serde::from_slice(bytes)?)
        }
        fn filter_value(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.filter(query, fields)?);
            }
            Ok(result)
        }
        fn resolve_fields(
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<&'static str>> {
            let known: &[&str] = &["id", "metrics"];
            let query_fields: Vec<String> = match query {
                pco_pack::serde_json::Value::Object(map) => {
                    map.keys()
                        .map(|k| {
                            k
                                .split_once('.')
                                .map(|(top, _)| top.to_string())
                                .unwrap_or(k.clone())
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            for field in &query_fields {
                if !known.contains(&field.as_str()) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            let mut all_fields = Vec::new();
            if fields.is_empty() {
                all_fields.extend(known);
            } else {
                for &k in known {
                    if fields.contains(&k)
                        || query_fields.iter().any(|q| q.as_str() == k)
                    {
                        all_fields.push(k);
                    }
                }
            }
            Ok(all_fields)
        }
    }
    #[inline]
    fn row_count(g: &mut Reader) -> pco_pack::anyhow::Result<usize> {
        let mut count = 0usize;
        if count == 0 {
            match g.id.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        if count == 0 {
            match g.metrics.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        Ok(count)
    }
    #[inline]
    fn expand_row(
        g: &mut Reader,
        row: usize,
    ) -> pco_pack::anyhow::Result<MapTupleRecord> {
        Ok(MapTupleRecord {
            id: g.id.pop_inner(row)?,
            metrics: g.metrics.pop_inner(row)?,
        })
    }
    impl Chunk {
        fn compute_row_count(
            reader: &mut Reader,
            fields: &[&str],
            chunk_size: u32,
        ) -> pco_pack::anyhow::Result<usize> {
            let has_loaded_payload = fields.contains(&"id")
                || fields.contains(&"metrics") || false;
            if !has_loaded_payload && false {
                return Ok(1);
            }
            if chunk_size > 0 {
                return Ok(chunk_size as usize);
            }
            let mut count = 0usize;
            if count == 0 && fields.contains(&"id") {
                let r = reader.id.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            if count == 0 && fields.contains(&"metrics") {
                let r = reader.metrics.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            let count = count;
            if count == 0 {
                return Err(
                    pco_pack::anyhow::anyhow!(
                        "Chunk has no row data and no index fields"
                    ),
                );
            }
            Ok(count)
        }
        /// Decompresses all payload columns and reconstructs the original rows.
        pub fn expand(self) -> pco_pack::anyhow::Result<Vec<MapTupleRecord>> {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(self.id.into_vec(), 2u32, Default::default()),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, (f64, i32)>,
                >>::new(self.metrics.into_vec(), 2u32, Default::default()),
            };
            let loaded_fields: &[&str] = &["id", "metrics"];
            let row_count = Self::compute_row_count(
                &mut reader,
                loaded_fields,
                self.chunk_size,
            )?;
            let mask = pco_pack::FilterMask::ones(row_count);
            let count = row_count;
            let mut results: Vec<MapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<HashMap<String, (f64, i32)>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&mask, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&mask, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(MapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Filters rows from compressed form using a JSON query.
        pub fn filter(
            &self,
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<MapTupleRecord>> {
            let fields = <MapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                fields,
            )?;
            let execution_plan = <MapTupleRecord as pco_pack::PcoFilter>::resolve_query(
                query,
            )?;
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, (f64, i32)>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                &fields,
                self.chunk_size,
            )?;
            let mut matches = pco_pack::FilterMask::ones(row_count);
            let mut plan: Vec<usize> = (0..execution_plan.len()).collect();
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            plan.sort_by_key(|&i| sizes[execution_plan[i].path[0]]);
            for i in plan {
                <MapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &execution_plan[i].path,
                    &execution_plan[i].filter,
                    &mut matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(Vec::new());
                }
            }
            let count = matches.count_ones();
            let mut results: Vec<MapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<HashMap<String, (f64, i32)>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&matches, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&matches, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(MapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Validates a projection: an unloaded payload column reads back as
        /// `Default`, so an unresolved or misspelled field name must not silently
        /// become zeroed values.
        pub fn validate_projection(fields: &[&str]) -> pco_pack::anyhow::Result<()> {
            let known: &[&str] = &["id", "metrics"];
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            Ok(())
        }
        /// Streams this chunk's matching rows into a consumer, mirroring `filter`
        /// but never materializing a row vector or a full row struct. `plan` and
        /// `fields` are the outputs of `PcoFilter::resolve_query` and
        /// `PcoPack::resolve_fields`; direct callers use this one-shot path, while
        /// `for_each` resolves once per stream and reuses scratch buffers via
        /// `fold_chunk`.
        pub fn fold_into<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<MapTupleRecord>,
        {
            Self::validate_projection(fields)?;
            let mut order = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            self.fold_chunk(plan, fields, &mut order, &mut matches, consumer)
        }
        /// Per-chunk streaming body. `order` and `matches` are stream-scope scratch
        /// reused across chunks: the filter order depends on this chunk's column sizes,
        /// so it is re-sorted here, but neither needs a fresh allocation.
        pub fn fold_chunk<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            order: &mut Vec<usize>,
            matches: &mut pco_pack::FilterMask,
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<MapTupleRecord>,
        {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    HashMap<String, (f64, i32)>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                fields,
                self.chunk_size,
            )?;
            if plan.is_empty() {
                let mut columns = Columns { reader: &mut reader };
                for row_index in 0..row_count {
                    consumer.consume(&mut columns, row_index)?;
                }
                return Ok(());
            }
            matches.reset_ones(row_count);
            order.clear();
            order.extend(0..plan.len());
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            order.sort_by_key(|&i| sizes[plan[i].path[0]]);
            for &i in order.iter() {
                <MapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &plan[i].path,
                    &plan[i].filter,
                    matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(());
                }
            }
            let mut columns = Columns { reader: &mut reader };
            matches
                .for_each_set_row(row_count, |row| consumer.consume(&mut columns, row))
        }
    }
};
#[derive(Clone)]
pub struct OptionMapTupleRecord {
    id: i64,
    metrics: Option<HashMap<String, (f32, i32)>>,
}
const _: () = {
    #[allow(unused)]
    use pco_pack::anyhow::Context;
    use pco_pack::serde::Serialize;
    /// Intermediate compressed form for [OptionMapTupleRecord] with metadata fields
    /// (index, timestamp bounds) uncompressed and payload columns
    /// stored as compressed ByteBuf. One instance per logical group.
    #[derive(
        pco_pack::serde::Serialize,
        pco_pack::serde::Deserialize,
        Default,
        Clone,
        PartialEq
    )]
    #[serde(crate = "pco_pack::serde")]
    pub struct Chunk {
        /// Actual rows written into this chunk. Unrelated to the `chunk_size` derive
        /// attribute, which only caps rows per chunk through the `CHUNK_SIZE` constant.
        #[serde(default)]
        pub chunk_size: u32,
        #[serde(default)]
        pub id: pco_pack::serde_bytes::ByteBuf,
        #[serde(default)]
        pub metrics: pco_pack::serde_bytes::ByteBuf,
    }
    #[derive(Clone, Default)]
    pub struct Reader {
        pub id: pco_pack::LazyReader<i64>,
        pub metrics: pco_pack::LazyReader<Option<HashMap<String, (f32, i32)>>>,
    }
    #[derive(Default)]
    pub struct Writer {
        pub id: Vec<i64>,
        pub metrics: Vec<Option<HashMap<String, (f32, i32)>>>,
    }
    /// Typed view over one chunk's decompressed columns, with one accessor per field.
    /// Fields outside the loaded projection return `Default`, matching `filter` semantics.
    /// Rows are read in ascending order only, mirroring the forward-only `PcoSerde::get`.
    /// Chunk bounds (`start_at`/`end_at`) have no accessors; they reach consumers only
    /// through `hydrate` rows, never through `fold!` projections.
    pub struct Columns<'a> {
        reader: &'a mut Reader,
    }
    impl Columns<'_> {
        pub fn id(&mut self, row: usize) -> pco_pack::anyhow::Result<i64> {
            self.reader.id.pop_inner(row)
        }
        pub fn metrics(
            &mut self,
            row: usize,
        ) -> pco_pack::anyhow::Result<Option<HashMap<String, (f32, i32)>>> {
            self.reader.metrics.pop_inner(row)
        }
    }
    /// Typed filter struct for [`#name`].
    #[derive(Clone, Default, Debug, pco_pack::serde::Deserialize)]
    #[serde(crate = "pco_pack::serde", deny_unknown_fields)]
    pub struct Filter {
        pub id: Option<pco_pack::I64Filter>,
        #[serde(flatten)]
        others: pco_pack::serde_json::Map<String, pco_pack::serde_json::Value>,
    }
    impl Filter {
        /// Create a new filter with the specified index and timestamp constraints.
        /// Additional fields can be set via `Index<&str>` access on the returned instance.
        pub fn new() -> Self {
            Self { ..Default::default() }
        }
        /// Get a filter value for an arbitrary field (e.g., nested fields).
        pub fn get(&self, field: &str) -> Option<&pco_pack::serde_json::Value> {
            self.others.get(field)
        }
        /// Set a filter value for an arbitrary field.
        pub fn set(&mut self, field: &str, value: pco_pack::serde_json::Value) {
            self.others.insert(field.to_string(), value);
        }
    }
    impl std::ops::Index<&str> for Filter {
        type Output = pco_pack::serde_json::Value;
        fn index(&self, field: &str) -> &Self::Output {
            self.others.get(field).unwrap_or(&pco_pack::serde_json::Value::Null)
        }
    }
    impl std::ops::IndexMut<&str> for Filter {
        fn index_mut(&mut self, field: &str) -> &mut Self::Output {
            self.others
                .entry(field.to_string())
                .or_insert(pco_pack::serde_json::Value::Null)
        }
    }
    impl TryFrom<Filter> for pco_pack::serde_json::Value {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: Filter) -> Result<Self, Self::Error> {
            let mut map = pco_pack::serde_json::Map::new();
            if let Some(ref v) = value.id {
                map.insert("id".to_string(), pco_pack::serde_json::to_value(v)?);
            }
            for (k, v) in &value.others {
                map.insert(k.clone(), v.clone());
            }
            Ok(pco_pack::serde_json::Value::Object(map))
        }
    }
    impl TryFrom<pco_pack::serde_json::Value> for Filter {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: pco_pack::serde_json::Value) -> Result<Self, Self::Error> {
            Ok(pco_pack::serde_json::from_value(value)?)
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoSerde for OptionMapTupleRecord {
        type Writer = Writer;
        type Reader = Reader;
        const CHEAP_TO_CLONE: bool = <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE
            && <Option<
                HashMap<String, (f32, i32)>,
            > as pco_pack::PcoSerde>::CHEAP_TO_CLONE;
        fn type_desc() -> pco_pack::TypeDesc {
            pco_pack::TypeDesc::struct_desc(
                "OptionMapTupleRecord",
                ::std::vec![
                    pco_pack::TypeField::new("id", < i64 as pco_pack::PcoSerde >
                    ::type_desc()), pco_pack::TypeField::new("metrics", < Option <
                    HashMap < String, (f32, i32) > > as pco_pack::PcoSerde >
                    ::type_desc())
                ],
            )
        }
        fn write(
            data: Vec<Self>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<Option<HashMap<String, (f32, i32)>>> = Vec::new();
                let mut colr_metrics: Vec<&Option<HashMap<String, (f32, i32)>>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <Option<
                    HashMap<String, (f32, i32)>,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn write_borrowed(
            data: &[&Self],
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_metrics: Vec<Option<HashMap<String, (f32, i32)>>> = Vec::new();
                let mut colr_metrics: Vec<&Option<HashMap<String, (f32, i32)>>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_metrics.push(rec.metrics.clone());
                    } else {
                        colr_metrics.push(&rec.metrics);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_metrics = if <Option<
                    HashMap<String, (f32, i32)>,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::write(
                        col_metrics,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_metrics,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn read(
            src: &mut std::io::Cursor<&[u8]>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Self::Reader> {
            let buf: &[u8] = src.get_ref();
            let pos = src.position() as usize;
            if pos + 8 > buf.len() {
                return Err(
                    pco_pack::anyhow::anyhow!("invalid data: expected length prefix"),
                );
            }
            let bl = {
                let mut bl_buf = [0u8; 8];
                bl_buf.copy_from_slice(&buf[pos..pos + 8]);
                u64::from_le_bytes(bl_buf) as usize
            };
            src.set_position(pos as u64 + 8);
            if bl == 0 {
                return Err(pco_pack::anyhow::anyhow!("invalid data: zero length"));
            }
            let data_start = src.position() as usize;
            if data_start + bl > buf.len() {
                return Err(pco_pack::anyhow::anyhow!("invalid data: truncated chunk"));
            }
            let mp = buf[data_start..data_start + bl].to_vec();
            src.set_position((data_start + bl) as u64);
            let rec: Chunk = match pco_pack::rmp_serde::from_slice(&mp) {
                Ok(r) => r,
                Err(e) => {
                    return Err(
                        pco_pack::anyhow::anyhow!("failed to deserialize chunk: {}", e),
                    );
                }
            };
            Ok(Reader {
                id: pco_pack::LazyReader::new(
                    rec.id.into_vec(),
                    2u32,
                    Default::default(),
                ),
                metrics: pco_pack::LazyReader::new(
                    rec.metrics.into_vec(),
                    2u32,
                    Default::default(),
                ),
            })
        }
        fn reader_len(reader: &mut Self::Reader) -> pco_pack::anyhow::Result<usize> {
            row_count(reader)
        }
        fn get(
            reader: &mut Self::Reader,
            index: usize,
        ) -> pco_pack::anyhow::Result<Option<Self>> {
            let row_count = row_count(reader)?;
            if index < row_count {
                expand_row(reader, index).map(Some)
            } else {
                Ok(None)
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoFilter for OptionMapTupleRecord {
        fn filter_bulk(
            reader: &mut Self::Reader,
            field: usize,
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            if field == 0usize {
                return reader.id.filter_in_group(filter, matches);
            }
            if field == 1usize {
                return reader.metrics.filter_in_group(filter, matches);
            }
            unreachable!("filter_bulk called for unknown field index {}", field);
        }
        fn filter_nested(
            reader: &mut Self::Reader,
            path: &[usize],
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            match path[0] {
                0usize => reader.id.filter_nested(&path[1..], filter, matches),
                1usize => reader.metrics.filter_nested(&path[1..], filter, matches),
                _ => unreachable!("filter_nested called with invalid path {:?}", path),
            }
        }
        fn filter_match(_value: &Self, _filter: &pco_pack::Filter) -> bool {
            false
        }
        fn resolve_filter(
            path: &str,
            json: &pco_pack::serde_json::Value,
        ) -> pco_pack::anyhow::Result<pco_pack::ResolvedFilter> {
            let (root, remainder) = match path.split_once('.') {
                Some((head, tail)) => (head, Some(tail)),
                None => (path, None),
            };
            match root {
                "" => {
                    if remainder.is_some() {
                        return Err(
                            pco_pack::anyhow::anyhow!(
                                "Empty field name cannot have a nested path"
                            ),
                        );
                    }
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0;
                    } else {
                        filter.path.insert(0, 0);
                    }
                    Ok(filter)
                }
                "id" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0usize;
                    } else {
                        filter.path.insert(0, 0usize);
                    }
                    Ok(filter)
                }
                "metrics" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoFilter>::resolve_filter(sub_path, json)?;
                    if sub_path.is_empty() {
                        filter.path[0] = 1usize;
                    } else {
                        filter.path.insert(0, 1usize);
                    }
                    Ok(filter)
                }
                _ => {
                    Err(
                        pco_pack::anyhow::anyhow!(
                            "Field path segment '{}' does not exist in schema definition",
                            root
                        ),
                    )
                }
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoPack for OptionMapTupleRecord {
        type Reader = Reader;
        type Chunk = Chunk;
        type Filter = Filter;
        type Columns<'a> = Columns<'a>;
        fn hydrate(
            columns: &mut Self::Columns<'_>,
            row: usize,
        ) -> pco_pack::anyhow::Result<Self> {
            expand_row(columns.reader, row)
        }
        fn columns(
            reader: &mut <Self as pco_pack::PcoSerde>::Reader,
        ) -> Self::Columns<'_> {
            Columns { reader }
        }
        fn fold_value<C>(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<Self>,
        {
            let mut base: Vec<&str> = fields.to_vec();
            base.extend_from_slice(<C as pco_pack::Consumer<Self>>::FIELDS);
            let fields = <OptionMapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                &base,
            )?;
            let plan = <OptionMapTupleRecord as pco_pack::PcoFilter>::resolve_query(
                query,
            )?;
            Self::Chunk::validate_projection(&fields)?;
            let mut order: Vec<usize> = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            for c in chunks {
                c.fold_chunk(&plan, &fields, &mut order, &mut matches, consumer)?;
            }
            Ok(())
        }
        fn write(data: Vec<Self>) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut result: Vec<Chunk> = Vec::new();
            for (_key, indices) in groups {
                for group_indices in indices.chunks(OptionMapTupleRecord::CHUNK_SIZE) {
                    let mut col_id: Vec<i64> = Vec::new();
                    let mut colr_id: Vec<&i64> = Vec::new();
                    let mut col_metrics: Vec<Option<HashMap<String, (f32, i32)>>> = Vec::new();
                    let mut colr_metrics: Vec<&Option<HashMap<String, (f32, i32)>>> = Vec::new();
                    for &idx in group_indices {
                        let rec = &data[idx];
                        if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_id.push(rec.id);
                        } else {
                            colr_id.push(&rec.id);
                        }
                        if <Option<
                            HashMap<String, (f32, i32)>,
                        > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_metrics.push(rec.metrics.clone());
                        } else {
                            colr_metrics.push(&rec.metrics);
                        }
                    }
                    let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <i64 as pco_pack::PcoSerde>::write(
                            col_id,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <i64 as pco_pack::PcoSerde>::write_borrowed(
                            &colr_id,
                            2u32,
                            Default::default(),
                        )?
                    };
                    let cb_metrics = if <Option<
                        HashMap<String, (f32, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <Option<
                            HashMap<String, (f32, i32)>,
                        > as pco_pack::PcoSerde>::write(
                            col_metrics,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <Option<
                            HashMap<String, (f32, i32)>,
                        > as pco_pack::PcoSerde>::write_borrowed(
                            &colr_metrics,
                            2u32,
                            Default::default(),
                        )?
                    };
                    debug_assert!(
                        ! group_indices.is_empty(),
                        "zero-row groups never reach the chunk writer"
                    );
                    let __pco_rows = group_indices.len();
                    debug_assert!(
                        __pco_rows <= u32::MAX as usize,
                        "chunk rows must fit the u32 chunk_size field"
                    );
                    let rec = Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        metrics: cb_metrics.into(),
                    };
                    result.push(rec);
                }
            }
            Ok(result)
        }
        fn read(chunks: Vec<Self::Chunk>) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.expand()?);
            }
            Ok(result)
        }
        fn to_bytes(chunks: &[Self::Chunk]) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut ser = pco_pack::rmp_serde::Serializer::new(&mut out)
                .with_struct_map();
            pco_pack::serde::Serialize::serialize(chunks, &mut ser)?;
            Ok(out)
        }
        fn from_bytes(bytes: &[u8]) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            Ok(pco_pack::rmp_serde::from_slice(bytes)?)
        }
        fn filter_value(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.filter(query, fields)?);
            }
            Ok(result)
        }
        fn resolve_fields(
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<&'static str>> {
            let known: &[&str] = &["id", "metrics"];
            let query_fields: Vec<String> = match query {
                pco_pack::serde_json::Value::Object(map) => {
                    map.keys()
                        .map(|k| {
                            k
                                .split_once('.')
                                .map(|(top, _)| top.to_string())
                                .unwrap_or(k.clone())
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            for field in &query_fields {
                if !known.contains(&field.as_str()) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            let mut all_fields = Vec::new();
            if fields.is_empty() {
                all_fields.extend(known);
            } else {
                for &k in known {
                    if fields.contains(&k)
                        || query_fields.iter().any(|q| q.as_str() == k)
                    {
                        all_fields.push(k);
                    }
                }
            }
            Ok(all_fields)
        }
    }
    #[inline]
    fn row_count(g: &mut Reader) -> pco_pack::anyhow::Result<usize> {
        let mut count = 0usize;
        if count == 0 {
            match g.id.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        if count == 0 {
            match g.metrics.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        Ok(count)
    }
    #[inline]
    fn expand_row(
        g: &mut Reader,
        row: usize,
    ) -> pco_pack::anyhow::Result<OptionMapTupleRecord> {
        Ok(OptionMapTupleRecord {
            id: g.id.pop_inner(row)?,
            metrics: g.metrics.pop_inner(row)?,
        })
    }
    impl Chunk {
        fn compute_row_count(
            reader: &mut Reader,
            fields: &[&str],
            chunk_size: u32,
        ) -> pco_pack::anyhow::Result<usize> {
            let has_loaded_payload = fields.contains(&"id")
                || fields.contains(&"metrics") || false;
            if !has_loaded_payload && false {
                return Ok(1);
            }
            if chunk_size > 0 {
                return Ok(chunk_size as usize);
            }
            let mut count = 0usize;
            if count == 0 && fields.contains(&"id") {
                let r = reader.id.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            if count == 0 && fields.contains(&"metrics") {
                let r = reader.metrics.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            let count = count;
            if count == 0 {
                return Err(
                    pco_pack::anyhow::anyhow!(
                        "Chunk has no row data and no index fields"
                    ),
                );
            }
            Ok(count)
        }
        /// Decompresses all payload columns and reconstructs the original rows.
        pub fn expand(self) -> pco_pack::anyhow::Result<Vec<OptionMapTupleRecord>> {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(self.id.into_vec(), 2u32, Default::default()),
                metrics: <pco_pack::LazyReader<
                    Option<HashMap<String, (f32, i32)>>,
                >>::new(self.metrics.into_vec(), 2u32, Default::default()),
            };
            let loaded_fields: &[&str] = &["id", "metrics"];
            let row_count = Self::compute_row_count(
                &mut reader,
                loaded_fields,
                self.chunk_size,
            )?;
            let mask = pco_pack::FilterMask::ones(row_count);
            let count = row_count;
            let mut results: Vec<OptionMapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<Option<HashMap<String, (f32, i32)>>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&mask, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&mask, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(OptionMapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Filters rows from compressed form using a JSON query.
        pub fn filter(
            &self,
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<OptionMapTupleRecord>> {
            let fields = <OptionMapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                fields,
            )?;
            let execution_plan = <OptionMapTupleRecord as pco_pack::PcoFilter>::resolve_query(
                query,
            )?;
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    Option<HashMap<String, (f32, i32)>>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                &fields,
                self.chunk_size,
            )?;
            let mut matches = pco_pack::FilterMask::ones(row_count);
            let mut plan: Vec<usize> = (0..execution_plan.len()).collect();
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            plan.sort_by_key(|&i| sizes[execution_plan[i].path[0]]);
            for i in plan {
                <OptionMapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &execution_plan[i].path,
                    &execution_plan[i].filter,
                    &mut matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(Vec::new());
                }
            }
            let count = matches.count_ones();
            let mut results: Vec<OptionMapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_metrics: Vec<Option<HashMap<String, (f32, i32)>>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&matches, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .metrics
                .gather_into(&matches, &mut col_metrics)
                .with_context(|| "reading field 'metrics'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_metrics = col_metrics.into_iter();
            for _ in 0..count {
                results
                    .push(OptionMapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        metrics: iter_metrics.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Validates a projection: an unloaded payload column reads back as
        /// `Default`, so an unresolved or misspelled field name must not silently
        /// become zeroed values.
        pub fn validate_projection(fields: &[&str]) -> pco_pack::anyhow::Result<()> {
            let known: &[&str] = &["id", "metrics"];
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            Ok(())
        }
        /// Streams this chunk's matching rows into a consumer, mirroring `filter`
        /// but never materializing a row vector or a full row struct. `plan` and
        /// `fields` are the outputs of `PcoFilter::resolve_query` and
        /// `PcoPack::resolve_fields`; direct callers use this one-shot path, while
        /// `for_each` resolves once per stream and reuses scratch buffers via
        /// `fold_chunk`.
        pub fn fold_into<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<OptionMapTupleRecord>,
        {
            Self::validate_projection(fields)?;
            let mut order = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            self.fold_chunk(plan, fields, &mut order, &mut matches, consumer)
        }
        /// Per-chunk streaming body. `order` and `matches` are stream-scope scratch
        /// reused across chunks: the filter order depends on this chunk's column sizes,
        /// so it is re-sorted here, but neither needs a fresh allocation.
        pub fn fold_chunk<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            order: &mut Vec<usize>,
            matches: &mut pco_pack::FilterMask,
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<OptionMapTupleRecord>,
        {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                metrics: <pco_pack::LazyReader<
                    Option<HashMap<String, (f32, i32)>>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"metrics") {
                        self.metrics.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                fields,
                self.chunk_size,
            )?;
            if plan.is_empty() {
                let mut columns = Columns { reader: &mut reader };
                for row_index in 0..row_count {
                    consumer.consume(&mut columns, row_index)?;
                }
                return Ok(());
            }
            matches.reset_ones(row_count);
            order.clear();
            order.extend(0..plan.len());
            let sizes: [usize; 2usize] = [self.id.len(), self.metrics.len()];
            order.sort_by_key(|&i| sizes[plan[i].path[0]]);
            for &i in order.iter() {
                <OptionMapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &plan[i].path,
                    &plan[i].filter,
                    matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(());
                }
            }
            let mut columns = Columns { reader: &mut reader };
            matches
                .for_each_set_row(row_count, |row| consumer.consume(&mut columns, row))
        }
    }
};
#[derive(Clone)]
pub struct VecMapTupleRecord {
    id: i64,
    batches: Vec<HashMap<String, (half::f16, i32)>>,
}
const _: () = {
    #[allow(unused)]
    use pco_pack::anyhow::Context;
    use pco_pack::serde::Serialize;
    /// Intermediate compressed form for [VecMapTupleRecord] with metadata fields
    /// (index, timestamp bounds) uncompressed and payload columns
    /// stored as compressed ByteBuf. One instance per logical group.
    #[derive(
        pco_pack::serde::Serialize,
        pco_pack::serde::Deserialize,
        Default,
        Clone,
        PartialEq
    )]
    #[serde(crate = "pco_pack::serde")]
    pub struct Chunk {
        /// Actual rows written into this chunk. Unrelated to the `chunk_size` derive
        /// attribute, which only caps rows per chunk through the `CHUNK_SIZE` constant.
        #[serde(default)]
        pub chunk_size: u32,
        #[serde(default)]
        pub id: pco_pack::serde_bytes::ByteBuf,
        #[serde(default)]
        pub batches: pco_pack::serde_bytes::ByteBuf,
    }
    #[derive(Clone, Default)]
    pub struct Reader {
        pub id: pco_pack::LazyReader<i64>,
        pub batches: pco_pack::LazyReader<Vec<HashMap<String, (half::f16, i32)>>>,
    }
    #[derive(Default)]
    pub struct Writer {
        pub id: Vec<i64>,
        pub batches: Vec<Vec<HashMap<String, (half::f16, i32)>>>,
    }
    /// Typed view over one chunk's decompressed columns, with one accessor per field.
    /// Fields outside the loaded projection return `Default`, matching `filter` semantics.
    /// Rows are read in ascending order only, mirroring the forward-only `PcoSerde::get`.
    /// Chunk bounds (`start_at`/`end_at`) have no accessors; they reach consumers only
    /// through `hydrate` rows, never through `fold!` projections.
    pub struct Columns<'a> {
        reader: &'a mut Reader,
    }
    impl Columns<'_> {
        pub fn id(&mut self, row: usize) -> pco_pack::anyhow::Result<i64> {
            self.reader.id.pop_inner(row)
        }
        pub fn batches(
            &mut self,
            row: usize,
        ) -> pco_pack::anyhow::Result<Vec<HashMap<String, (half::f16, i32)>>> {
            self.reader.batches.pop_inner(row)
        }
    }
    /// Typed filter struct for [`#name`].
    #[derive(Clone, Default, Debug, pco_pack::serde::Deserialize)]
    #[serde(crate = "pco_pack::serde", deny_unknown_fields)]
    pub struct Filter {
        pub id: Option<pco_pack::I64Filter>,
        #[serde(flatten)]
        others: pco_pack::serde_json::Map<String, pco_pack::serde_json::Value>,
    }
    impl Filter {
        /// Create a new filter with the specified index and timestamp constraints.
        /// Additional fields can be set via `Index<&str>` access on the returned instance.
        pub fn new() -> Self {
            Self { ..Default::default() }
        }
        /// Get a filter value for an arbitrary field (e.g., nested fields).
        pub fn get(&self, field: &str) -> Option<&pco_pack::serde_json::Value> {
            self.others.get(field)
        }
        /// Set a filter value for an arbitrary field.
        pub fn set(&mut self, field: &str, value: pco_pack::serde_json::Value) {
            self.others.insert(field.to_string(), value);
        }
    }
    impl std::ops::Index<&str> for Filter {
        type Output = pco_pack::serde_json::Value;
        fn index(&self, field: &str) -> &Self::Output {
            self.others.get(field).unwrap_or(&pco_pack::serde_json::Value::Null)
        }
    }
    impl std::ops::IndexMut<&str> for Filter {
        fn index_mut(&mut self, field: &str) -> &mut Self::Output {
            self.others
                .entry(field.to_string())
                .or_insert(pco_pack::serde_json::Value::Null)
        }
    }
    impl TryFrom<Filter> for pco_pack::serde_json::Value {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: Filter) -> Result<Self, Self::Error> {
            let mut map = pco_pack::serde_json::Map::new();
            if let Some(ref v) = value.id {
                map.insert("id".to_string(), pco_pack::serde_json::to_value(v)?);
            }
            for (k, v) in &value.others {
                map.insert(k.clone(), v.clone());
            }
            Ok(pco_pack::serde_json::Value::Object(map))
        }
    }
    impl TryFrom<pco_pack::serde_json::Value> for Filter {
        type Error = pco_pack::anyhow::Error;
        fn try_from(value: pco_pack::serde_json::Value) -> Result<Self, Self::Error> {
            Ok(pco_pack::serde_json::from_value(value)?)
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoSerde for VecMapTupleRecord {
        type Writer = Writer;
        type Reader = Reader;
        const CHEAP_TO_CLONE: bool = <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE
            && <Vec<
                HashMap<String, (half::f16, i32)>,
            > as pco_pack::PcoSerde>::CHEAP_TO_CLONE;
        fn type_desc() -> pco_pack::TypeDesc {
            pco_pack::TypeDesc::struct_desc(
                "VecMapTupleRecord",
                ::std::vec![
                    pco_pack::TypeField::new("id", < i64 as pco_pack::PcoSerde >
                    ::type_desc()), pco_pack::TypeField::new("batches", < Vec < HashMap <
                    String, (half::f16, i32) > > as pco_pack::PcoSerde > ::type_desc())
                ],
            )
        }
        fn write(
            data: Vec<Self>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_batches: Vec<Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                let mut colr_batches: Vec<&Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_batches.push(rec.batches.clone());
                    } else {
                        colr_batches.push(&rec.batches);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_batches = if <Vec<
                    HashMap<String, (half::f16, i32)>,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::write(
                        col_batches,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_batches,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        batches: cb_batches.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn write_borrowed(
            data: &[&Self],
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut records: Vec<Chunk> = Vec::with_capacity(groups.len());
            for (_key, indices) in groups {
                let mut col_id: Vec<i64> = Vec::new();
                let mut colr_id: Vec<&i64> = Vec::new();
                let mut col_batches: Vec<Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                let mut colr_batches: Vec<&Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                for &idx in indices.iter() {
                    let rec = &data[idx];
                    if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_id.push(rec.id);
                    } else {
                        colr_id.push(&rec.id);
                    }
                    if <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        col_batches.push(rec.batches.clone());
                    } else {
                        colr_batches.push(&rec.batches);
                    }
                }
                let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <i64 as pco_pack::PcoSerde>::write(col_id, 2u32, Default::default())?
                } else {
                    <i64 as pco_pack::PcoSerde>::write_borrowed(
                        &colr_id,
                        2u32,
                        Default::default(),
                    )?
                };
                let cb_batches = if <Vec<
                    HashMap<String, (half::f16, i32)>,
                > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                    <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::write(
                        col_batches,
                        2u32,
                        Default::default(),
                    )?
                } else {
                    <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::write_borrowed(
                        &colr_batches,
                        2u32,
                        Default::default(),
                    )?
                };
                debug_assert!(
                    ! indices.is_empty(), "zero-row groups never reach the chunk writer"
                );
                let __pco_rows = indices.len();
                debug_assert!(
                    __pco_rows <= u32::MAX as usize,
                    "chunk rows must fit the u32 chunk_size field"
                );
                records
                    .push(Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        batches: cb_batches.into(),
                    });
            }
            let mut out = Vec::new();
            for rec in records {
                let mut msgpack = Vec::new();
                rec.serialize(
                    &mut pco_pack::rmp_serde::Serializer::new(&mut msgpack)
                        .with_struct_map(),
                )?;
                out.extend_from_slice(&(msgpack.len() as u64).to_le_bytes());
                out.extend_from_slice(&msgpack);
            }
            Ok(out)
        }
        fn read(
            src: &mut std::io::Cursor<&[u8]>,
            _float_round: u32,
            _time_round: pco_pack::chrono::Duration,
        ) -> pco_pack::anyhow::Result<Self::Reader> {
            let buf: &[u8] = src.get_ref();
            let pos = src.position() as usize;
            if pos + 8 > buf.len() {
                return Err(
                    pco_pack::anyhow::anyhow!("invalid data: expected length prefix"),
                );
            }
            let bl = {
                let mut bl_buf = [0u8; 8];
                bl_buf.copy_from_slice(&buf[pos..pos + 8]);
                u64::from_le_bytes(bl_buf) as usize
            };
            src.set_position(pos as u64 + 8);
            if bl == 0 {
                return Err(pco_pack::anyhow::anyhow!("invalid data: zero length"));
            }
            let data_start = src.position() as usize;
            if data_start + bl > buf.len() {
                return Err(pco_pack::anyhow::anyhow!("invalid data: truncated chunk"));
            }
            let mp = buf[data_start..data_start + bl].to_vec();
            src.set_position((data_start + bl) as u64);
            let rec: Chunk = match pco_pack::rmp_serde::from_slice(&mp) {
                Ok(r) => r,
                Err(e) => {
                    return Err(
                        pco_pack::anyhow::anyhow!("failed to deserialize chunk: {}", e),
                    );
                }
            };
            Ok(Reader {
                id: pco_pack::LazyReader::new(
                    rec.id.into_vec(),
                    2u32,
                    Default::default(),
                ),
                batches: pco_pack::LazyReader::new(
                    rec.batches.into_vec(),
                    2u32,
                    Default::default(),
                ),
            })
        }
        fn reader_len(reader: &mut Self::Reader) -> pco_pack::anyhow::Result<usize> {
            row_count(reader)
        }
        fn get(
            reader: &mut Self::Reader,
            index: usize,
        ) -> pco_pack::anyhow::Result<Option<Self>> {
            let row_count = row_count(reader)?;
            if index < row_count {
                expand_row(reader, index).map(Some)
            } else {
                Ok(None)
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoFilter for VecMapTupleRecord {
        fn filter_bulk(
            reader: &mut Self::Reader,
            field: usize,
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            if field == 0usize {
                return reader.id.filter_in_group(filter, matches);
            }
            if field == 1usize {
                return reader.batches.filter_in_group(filter, matches);
            }
            unreachable!("filter_bulk called for unknown field index {}", field);
        }
        fn filter_nested(
            reader: &mut Self::Reader,
            path: &[usize],
            filter: &pco_pack::Filter,
            matches: &mut pco_pack::FilterMask,
        ) -> pco_pack::anyhow::Result<()> {
            match path[0] {
                0usize => reader.id.filter_nested(&path[1..], filter, matches),
                1usize => reader.batches.filter_nested(&path[1..], filter, matches),
                _ => unreachable!("filter_nested called with invalid path {:?}", path),
            }
        }
        fn filter_match(_value: &Self, _filter: &pco_pack::Filter) -> bool {
            false
        }
        fn resolve_filter(
            path: &str,
            json: &pco_pack::serde_json::Value,
        ) -> pco_pack::anyhow::Result<pco_pack::ResolvedFilter> {
            let (root, remainder) = match path.split_once('.') {
                Some((head, tail)) => (head, Some(tail)),
                None => (path, None),
            };
            match root {
                "" => {
                    if remainder.is_some() {
                        return Err(
                            pco_pack::anyhow::anyhow!(
                                "Empty field name cannot have a nested path"
                            ),
                        );
                    }
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0;
                    } else {
                        filter.path.insert(0, 0);
                    }
                    Ok(filter)
                }
                "id" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <i64 as pco_pack::PcoFilter>::resolve_filter(
                        sub_path,
                        json,
                    )?;
                    if sub_path.is_empty() {
                        filter.path[0] = 0usize;
                    } else {
                        filter.path.insert(0, 0usize);
                    }
                    Ok(filter)
                }
                "batches" => {
                    let sub_path = remainder.unwrap_or("");
                    let mut filter = <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoFilter>::resolve_filter(sub_path, json)?;
                    if sub_path.is_empty() {
                        filter.path[0] = 1usize;
                    } else {
                        filter.path.insert(0, 1usize);
                    }
                    Ok(filter)
                }
                _ => {
                    Err(
                        pco_pack::anyhow::anyhow!(
                            "Field path segment '{}' does not exist in schema definition",
                            root
                        ),
                    )
                }
            }
        }
    }
    #[automatically_derived]
    impl pco_pack::PcoPack for VecMapTupleRecord {
        type Reader = Reader;
        type Chunk = Chunk;
        type Filter = Filter;
        type Columns<'a> = Columns<'a>;
        fn hydrate(
            columns: &mut Self::Columns<'_>,
            row: usize,
        ) -> pco_pack::anyhow::Result<Self> {
            expand_row(columns.reader, row)
        }
        fn columns(
            reader: &mut <Self as pco_pack::PcoSerde>::Reader,
        ) -> Self::Columns<'_> {
            Columns { reader }
        }
        fn fold_value<C>(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<Self>,
        {
            let mut base: Vec<&str> = fields.to_vec();
            base.extend_from_slice(<C as pco_pack::Consumer<Self>>::FIELDS);
            let fields = <VecMapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                &base,
            )?;
            let plan = <VecMapTupleRecord as pco_pack::PcoFilter>::resolve_query(query)?;
            Self::Chunk::validate_projection(&fields)?;
            let mut order: Vec<usize> = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            for c in chunks {
                c.fold_chunk(&plan, &fields, &mut order, &mut matches, consumer)?;
            }
            Ok(())
        }
        fn write(data: Vec<Self>) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            let mut groups: pco_pack::ahash::HashMap<(), Vec<usize>> = Default::default();
            for (i, _) in data.iter().enumerate() {
                groups.entry(()).or_default().push(i);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by(|a, b| Ord::cmp(&a.0, &b.0));
            let mut result: Vec<Chunk> = Vec::new();
            for (_key, indices) in groups {
                for group_indices in indices.chunks(VecMapTupleRecord::CHUNK_SIZE) {
                    let mut col_id: Vec<i64> = Vec::new();
                    let mut colr_id: Vec<&i64> = Vec::new();
                    let mut col_batches: Vec<Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                    let mut colr_batches: Vec<&Vec<HashMap<String, (half::f16, i32)>>> = Vec::new();
                    for &idx in group_indices {
                        let rec = &data[idx];
                        if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_id.push(rec.id);
                        } else {
                            colr_id.push(&rec.id);
                        }
                        if <Vec<
                            HashMap<String, (half::f16, i32)>,
                        > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                            col_batches.push(rec.batches.clone());
                        } else {
                            colr_batches.push(&rec.batches);
                        }
                    }
                    let cb_id = if <i64 as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <i64 as pco_pack::PcoSerde>::write(
                            col_id,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <i64 as pco_pack::PcoSerde>::write_borrowed(
                            &colr_id,
                            2u32,
                            Default::default(),
                        )?
                    };
                    let cb_batches = if <Vec<
                        HashMap<String, (half::f16, i32)>,
                    > as pco_pack::PcoSerde>::CHEAP_TO_CLONE {
                        <Vec<
                            HashMap<String, (half::f16, i32)>,
                        > as pco_pack::PcoSerde>::write(
                            col_batches,
                            2u32,
                            Default::default(),
                        )?
                    } else {
                        <Vec<
                            HashMap<String, (half::f16, i32)>,
                        > as pco_pack::PcoSerde>::write_borrowed(
                            &colr_batches,
                            2u32,
                            Default::default(),
                        )?
                    };
                    debug_assert!(
                        ! group_indices.is_empty(),
                        "zero-row groups never reach the chunk writer"
                    );
                    let __pco_rows = group_indices.len();
                    debug_assert!(
                        __pco_rows <= u32::MAX as usize,
                        "chunk rows must fit the u32 chunk_size field"
                    );
                    let rec = Chunk {
                        chunk_size: __pco_rows as u32,
                        id: cb_id.into(),
                        batches: cb_batches.into(),
                    };
                    result.push(rec);
                }
            }
            Ok(result)
        }
        fn read(chunks: Vec<Self::Chunk>) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.expand()?);
            }
            Ok(result)
        }
        fn to_bytes(chunks: &[Self::Chunk]) -> pco_pack::anyhow::Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut ser = pco_pack::rmp_serde::Serializer::new(&mut out)
                .with_struct_map();
            pco_pack::serde::Serialize::serialize(chunks, &mut ser)?;
            Ok(out)
        }
        fn from_bytes(bytes: &[u8]) -> pco_pack::anyhow::Result<Vec<Self::Chunk>> {
            Ok(pco_pack::rmp_serde::from_slice(bytes)?)
        }
        fn filter_value(
            chunks: &[Self::Chunk],
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<Self>> {
            let mut result = Vec::new();
            for c in chunks {
                result.extend(c.filter(query, fields)?);
            }
            Ok(result)
        }
        fn resolve_fields(
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<&'static str>> {
            let known: &[&str] = &["id", "batches"];
            let query_fields: Vec<String> = match query {
                pco_pack::serde_json::Value::Object(map) => {
                    map.keys()
                        .map(|k| {
                            k
                                .split_once('.')
                                .map(|(top, _)| top.to_string())
                                .unwrap_or(k.clone())
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            for field in &query_fields {
                if !known.contains(&field.as_str()) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            let mut all_fields = Vec::new();
            if fields.is_empty() {
                all_fields.extend(known);
            } else {
                for &k in known {
                    if fields.contains(&k)
                        || query_fields.iter().any(|q| q.as_str() == k)
                    {
                        all_fields.push(k);
                    }
                }
            }
            Ok(all_fields)
        }
    }
    #[inline]
    fn row_count(g: &mut Reader) -> pco_pack::anyhow::Result<usize> {
        let mut count = 0usize;
        if count == 0 {
            match g.id.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        if count == 0 {
            match g.batches.row_count() {
                Ok(n) if n > 0 => count = n,
                Err(e) => return Err(e),
                _ => {}
            }
        }
        Ok(count)
    }
    #[inline]
    fn expand_row(
        g: &mut Reader,
        row: usize,
    ) -> pco_pack::anyhow::Result<VecMapTupleRecord> {
        Ok(VecMapTupleRecord {
            id: g.id.pop_inner(row)?,
            batches: g.batches.pop_inner(row)?,
        })
    }
    impl Chunk {
        fn compute_row_count(
            reader: &mut Reader,
            fields: &[&str],
            chunk_size: u32,
        ) -> pco_pack::anyhow::Result<usize> {
            let has_loaded_payload = fields.contains(&"id")
                || fields.contains(&"batches") || false;
            if !has_loaded_payload && false {
                return Ok(1);
            }
            if chunk_size > 0 {
                return Ok(chunk_size as usize);
            }
            let mut count = 0usize;
            if count == 0 && fields.contains(&"id") {
                let r = reader.id.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            if count == 0 && fields.contains(&"batches") {
                let r = reader.batches.row_count();
                match r {
                    Ok(n) if n > 0 => count = n,
                    Err(e) => return Err(e),
                    _ => {}
                }
            }
            let count = count;
            if count == 0 {
                return Err(
                    pco_pack::anyhow::anyhow!(
                        "Chunk has no row data and no index fields"
                    ),
                );
            }
            Ok(count)
        }
        /// Decompresses all payload columns and reconstructs the original rows.
        pub fn expand(self) -> pco_pack::anyhow::Result<Vec<VecMapTupleRecord>> {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(self.id.into_vec(), 2u32, Default::default()),
                batches: <pco_pack::LazyReader<
                    Vec<HashMap<String, (half::f16, i32)>>,
                >>::new(self.batches.into_vec(), 2u32, Default::default()),
            };
            let loaded_fields: &[&str] = &["id", "batches"];
            let row_count = Self::compute_row_count(
                &mut reader,
                loaded_fields,
                self.chunk_size,
            )?;
            let mask = pco_pack::FilterMask::ones(row_count);
            let count = row_count;
            let mut results: Vec<VecMapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_batches: Vec<Vec<HashMap<String, (half::f16, i32)>>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&mask, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .batches
                .gather_into(&mask, &mut col_batches)
                .with_context(|| "reading field 'batches'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_batches = col_batches.into_iter();
            for _ in 0..count {
                results
                    .push(VecMapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        batches: iter_batches.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Filters rows from compressed form using a JSON query.
        pub fn filter(
            &self,
            query: &pco_pack::serde_json::Value,
            fields: &[&str],
        ) -> pco_pack::anyhow::Result<Vec<VecMapTupleRecord>> {
            let fields = <VecMapTupleRecord as pco_pack::PcoPack>::resolve_fields(
                query,
                fields,
            )?;
            let execution_plan = <VecMapTupleRecord as pco_pack::PcoFilter>::resolve_query(
                query,
            )?;
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                batches: <pco_pack::LazyReader<
                    Vec<HashMap<String, (half::f16, i32)>>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"batches") {
                        self.batches.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                &fields,
                self.chunk_size,
            )?;
            let mut matches = pco_pack::FilterMask::ones(row_count);
            let mut plan: Vec<usize> = (0..execution_plan.len()).collect();
            let sizes: [usize; 2usize] = [self.id.len(), self.batches.len()];
            plan.sort_by_key(|&i| sizes[execution_plan[i].path[0]]);
            for i in plan {
                <VecMapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &execution_plan[i].path,
                    &execution_plan[i].filter,
                    &mut matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(Vec::new());
                }
            }
            let count = matches.count_ones();
            let mut results: Vec<VecMapTupleRecord> = Vec::with_capacity(count);
            let mut col_id: Vec<i64> = Vec::with_capacity(count);
            let mut col_batches: Vec<Vec<HashMap<String, (half::f16, i32)>>> = Vec::with_capacity(
                count,
            );
            reader
                .id
                .gather_into(&matches, &mut col_id)
                .with_context(|| "reading field 'id'")?;
            reader
                .batches
                .gather_into(&matches, &mut col_batches)
                .with_context(|| "reading field 'batches'")?;
            let mut iter_id = col_id.into_iter();
            let mut iter_batches = col_batches.into_iter();
            for _ in 0..count {
                results
                    .push(VecMapTupleRecord {
                        id: iter_id.next().unwrap_or_default(),
                        batches: iter_batches.next().unwrap_or_default(),
                    });
            }
            Ok(results)
        }
        /// Validates a projection: an unloaded payload column reads back as
        /// `Default`, so an unresolved or misspelled field name must not silently
        /// become zeroed values.
        pub fn validate_projection(fields: &[&str]) -> pco_pack::anyhow::Result<()> {
            let known: &[&str] = &["id", "batches"];
            for &field in fields {
                if field.contains('.') {
                    let top = field.split_once('.').map(|(t, _)| t).unwrap_or(field);
                    return Err(
                        pco_pack::anyhow::anyhow!(
                            "Nested field path '{field}' is not supported; use '{top}' instead when specifying which fields to load",
                        ),
                    );
                }
                if !known.contains(&field) {
                    return Err(pco_pack::anyhow::anyhow!("Unknown field: {}", field));
                }
            }
            Ok(())
        }
        /// Streams this chunk's matching rows into a consumer, mirroring `filter`
        /// but never materializing a row vector or a full row struct. `plan` and
        /// `fields` are the outputs of `PcoFilter::resolve_query` and
        /// `PcoPack::resolve_fields`; direct callers use this one-shot path, while
        /// `for_each` resolves once per stream and reuses scratch buffers via
        /// `fold_chunk`.
        pub fn fold_into<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<VecMapTupleRecord>,
        {
            Self::validate_projection(fields)?;
            let mut order = Vec::new();
            let mut matches = pco_pack::FilterMask::ones(0);
            self.fold_chunk(plan, fields, &mut order, &mut matches, consumer)
        }
        /// Per-chunk streaming body. `order` and `matches` are stream-scope scratch
        /// reused across chunks: the filter order depends on this chunk's column sizes,
        /// so it is re-sorted here, but neither needs a fresh allocation.
        pub fn fold_chunk<C>(
            &self,
            plan: &[pco_pack::ResolvedFilter],
            fields: &[&str],
            order: &mut Vec<usize>,
            matches: &mut pco_pack::FilterMask,
            consumer: &mut C,
        ) -> pco_pack::anyhow::Result<()>
        where
            C: pco_pack::Consumer<VecMapTupleRecord>,
        {
            let mut reader = Reader {
                id: <pco_pack::LazyReader<
                    i64,
                >>::new(
                    if fields.is_empty() || fields.contains(&"id") {
                        self.id.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
                batches: <pco_pack::LazyReader<
                    Vec<HashMap<String, (half::f16, i32)>>,
                >>::new(
                    if fields.is_empty() || fields.contains(&"batches") {
                        self.batches.to_vec()
                    } else {
                        Vec::new()
                    },
                    2u32,
                    Default::default(),
                ),
            };
            let row_count = Self::compute_row_count(
                &mut reader,
                fields,
                self.chunk_size,
            )?;
            if plan.is_empty() {
                let mut columns = Columns { reader: &mut reader };
                for row_index in 0..row_count {
                    consumer.consume(&mut columns, row_index)?;
                }
                return Ok(());
            }
            matches.reset_ones(row_count);
            order.clear();
            order.extend(0..plan.len());
            let sizes: [usize; 2usize] = [self.id.len(), self.batches.len()];
            order.sort_by_key(|&i| sizes[plan[i].path[0]]);
            for &i in order.iter() {
                <VecMapTupleRecord as pco_pack::PcoFilter>::filter_step(
                    &mut reader,
                    &plan[i].path,
                    &plan[i].filter,
                    matches,
                )?;
                if !matches.any_set_in_range(0..row_count) {
                    return Ok(());
                }
            }
            let mut columns = Columns { reader: &mut reader };
            matches
                .for_each_set_row(row_count, |row| consumer.consume(&mut columns, row))
        }
    }
};

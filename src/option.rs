use super::*;

pub struct OptionReader<T: PcoSerde>
where
    T::Reader: Clone + Default,
{
    /// Indices where `Some` values are present.
    pub presence_indices: Arc<[u32]>,
    /// Total number of rows (Some + None) in this column.
    pub total_rows: usize,
    /// Reader for only the present values.
    pub inner_reader: T::Reader,
    /// Current position in the full row space.
    pub current_idx: usize,
    /// Current position in `presence_indices` / inner data.
    pub presence_idx: usize,
}

impl<T: PcoSerde> Default for OptionReader<T>
where
    T::Reader: Clone + Default,
{
    fn default() -> Self {
        Self {
            presence_indices: Arc::new([]),
            total_rows: 0,
            inner_reader: T::Reader::default(),
            current_idx: 0,
            presence_idx: 0,
        }
    }
}

impl<T: PcoSerde> Clone for OptionReader<T>
where
    T::Reader: Clone + Default,
{
    fn clone(&self) -> Self {
        Self {
            presence_indices: self.presence_indices.clone(),
            total_rows: self.total_rows,
            inner_reader: self.inner_reader.clone(),
            current_idx: self.current_idx,
            presence_idx: self.presence_idx,
        }
    }
}

impl<T: PcoSerde + Default> PcoSerde for Option<T>
where
    T::Reader: Clone + Default,
{
    type Writer = ();
    type Reader = OptionReader<T>;

    fn type_desc() -> TypeDesc {
        TypeDesc::option(T::type_desc())
    }

    const CHEAP_TO_CLONE: bool = T::CHEAP_TO_CLONE;

    /// The wrapper always prepends a header of its own (the inner's, hoisted
    /// only when the inner writer really pushed one), so it satisfies the
    /// prefix contract for any `T`.
    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<Option<T>>, float_round: u32, time_round: chrono::Duration) -> Result<Vec<u8>> {
        let total_rows = data.len();
        let mut presence_indices = Vec::with_capacity(data.len());
        let mut inner_values = Vec::with_capacity(data.len());
        for (i, v) in data.into_iter().enumerate() {
            if let Some(value) = v {
                presence_indices.push(i as u32);
                inner_values.push(value);
            }
        }
        let config = pco_util::config();
        // total_rows rides at the end of the presence stream: indices ascend
        // and stay below total_rows, so the trailing element is unambiguous
        // and the inner body stays the blob's last region.
        presence_indices.push(total_rows as u32);
        let presence_bytes = pco::standalone::simple_compress::<u32>(&presence_indices, &config)?;
        let (header, body) = bounds::split_header::<T>(T::write(inner_values, float_round, time_round)?);
        let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + presence_bytes.len() + body.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&presence_bytes);
        out.extend_from_slice(&body);
        Ok(out)
    }

    fn write_borrowed(values: &[&Self], float_round: u32, time_round: chrono::Duration) -> Result<Vec<u8>> {
        let total_rows = values.len();
        let mut presence_indices = Vec::with_capacity(values.len());
        let mut inner_values: Vec<&T> = Vec::with_capacity(values.len());
        for (i, v) in values.iter().enumerate() {
            if let Some(inner) = *v {
                presence_indices.push(i as u32);
                inner_values.push(inner);
            }
        }
        let config = pco_util::config();
        presence_indices.push(total_rows as u32);
        let presence_bytes = pco::standalone::simple_compress::<u32>(&presence_indices, &config)?;
        let (header, body) = bounds::split_header::<T>(T::write_borrowed(&inner_values, float_round, time_round)?);
        let mut out = Vec::with_capacity(bounds::BOUNDS_PREFIX_LEN + presence_bytes.len() + body.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&presence_bytes);
        out.extend_from_slice(&body);
        Ok(out)
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, time_round: chrono::Duration) -> Result<Self::Reader> {
        let buf = *src.get_ref();
        src.set_position(bounds::strip_prefix(buf, src.position() as usize) as u64);
        let mut presence_indices: Vec<u32> = pco_util::decompress(src)?;
        let Some(total_rows) = presence_indices.pop() else {
            anyhow::bail!("option column missing total_rows trailer");
        };
        let inner_reader =
            if presence_indices.is_empty() { T::Reader::default() } else { T::read(src, float_round, time_round)? };
        Ok(OptionReader {
            presence_indices: presence_indices.into(),
            total_rows: total_rows as usize,
            inner_reader,
            current_idx: 0,
            presence_idx: 0,
        })
    }

    /// The hoisted inner header answers for the whole column: `None` rows
    /// never match, so an excluded inner domain rules out every row.
    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        T::metadata_excludes(compressed, filter)
    }

    fn reader_len(reader: &mut Self::Reader) -> Result<usize> {
        Ok(reader.total_rows)
    }

    fn get(reader: &mut Self::Reader, index: usize) -> Result<Option<Self>> {
        if index >= reader.total_rows {
            return Ok(None);
        }
        // First, advance past any presence entries that are strictly less than this index.
        // This positions presence_idx at the first entry that could match `index`.
        while let Some(&presence) = reader.presence_indices.get(reader.presence_idx) {
            if presence < index as u32 {
                reader.presence_idx += 1;
            } else {
                break;
            }
        }
        // Now check if the current presence entry matches this index.
        if let Some(&presence) = reader.presence_indices.get(reader.presence_idx)
            && presence == index as u32
        {
            let inner_value = T::get(&mut reader.inner_reader, reader.presence_idx)?;
            reader.presence_idx += 1;
            reader.current_idx = index + 1;
            return Ok(Some(inner_value));
        }
        // This row is None.
        reader.current_idx = index + 1;
        Ok(Some(None))
    }

    /// Chunk-major survivor gather: each surviving row projects onto the
    /// inner (present-values-only) row space, the inner column gathers there
    /// with its own typed loop, and rows take ownership of the owned values
    /// it produced, so the per-survivor clone `get` paid out of the cached
    /// chunk is gone. Absent rows, rows past the column, and rows the
    /// forward cursor has already passed read `None` exactly as `get`
    /// answers; a corrupt inner stream surfaces as an error through the
    /// inner column's own gather contract.
    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> anyhow::Result<()>
    where
        Self: Default,
    {
        let inner_count = reader.presence_indices.len();
        let mut inner_mask = vec![0u64; inner_count.div_ceil(64)];
        let mut present: Vec<bool> = Vec::new();
        let mut p = reader.presence_idx;
        let mut last_row: Option<usize> = None;
        let mut projected_any = false;
        for_each_set_bit(mask, |row| {
            if row >= reader.total_rows || row < reader.current_idx {
                present.push(false);
                return Ok(());
            }
            while p < inner_count && (reader.presence_indices[p] as usize) < row {
                p += 1;
            }
            if p < inner_count && (reader.presence_indices[p] as usize) == row {
                inner_mask[p >> 6] |= 1 << (p & 63);
                p += 1;
                projected_any = true;
                present.push(true);
            } else {
                present.push(false);
            }
            last_row = Some(row);
            Ok(())
        })?;
        let mut inner: Vec<T> = Vec::new();
        // An all-`None` survivor set projects no bits: skip the inner gather
        // entirely so a cursor-advancing inner reader is left untouched.
        if projected_any {
            let inner_mask = FilterMask::from_raw_words(inner_mask);
            T::gather(&mut reader.inner_reader, &inner_mask, &mut inner)?;
        }
        let mut it = inner.into_iter();
        out.extend(present.into_iter().map(|hit| if hit { it.next() } else { None }));
        reader.presence_idx = p;
        if let Some(row) = last_row {
            reader.current_idx = row + 1;
        }
        Ok(())
    }
}

impl<T: PcoFilter + Default> PcoFilter for Option<T>
where
    T::Reader: Clone + Default,
{
    fn filter_bulk(reader: &mut Self::Reader, field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        if reader.presence_indices.is_empty() {
            matches.fill(false);
            return Ok(());
        }
        let total_rows = reader.total_rows;
        let inner_count = reader.presence_indices.len();
        // Build a mask over the compressed inner data (only Some values)
        let mut inner_matches = FilterMask::ones(inner_count);
        T::filter_bulk(&mut reader.inner_reader, field, filter, &mut inner_matches)?;
        // Map inner results back to original row positions
        let mut matches_vec = vec![false; total_rows];
        for (pi, &orig_idx) in reader.presence_indices.iter().enumerate() {
            if inner_matches.as_bitslice()[pi] {
                matches_vec[orig_idx as usize] = true;
            }
        }
        matches.and_with(&FilterMask::from_bool_slice(&matches_vec));
        Ok(())
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        match value {
            Some(inner) => T::filter_match(inner, filter),
            None => false,
        }
    }

    fn filter_nested(
        reader: &mut Self::Reader, path: &[usize], filter: &Filter, matches: &mut FilterMask,
    ) -> Result<()> {
        if reader.presence_indices.is_empty() {
            matches.fill(false);
            return Ok(());
        }
        let total_rows = reader.total_rows;
        let inner_count = reader.presence_indices.len();
        let mut inner_matches = FilterMask::ones(inner_count);
        T::filter_nested(&mut reader.inner_reader, path, filter, &mut inner_matches)?;
        // Map inner results back to original row positions
        let mut matches_vec = vec![false; total_rows];
        for (pi, &orig_idx) in reader.presence_indices.iter().enumerate() {
            if inner_matches.as_bitslice()[pi] {
                matches_vec[orig_idx as usize] = true;
            }
        }
        matches.and_with(&FilterMask::from_bool_slice(&matches_vec));
        Ok(())
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> Result<ResolvedFilter> {
        T::resolve_filter(path, json)
    }
}

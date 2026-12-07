use super::*;

impl<T: VecPackable> PcoSerde for Vec<T>
where
    <T as VecPackable>::VecWriter: Default,
    <T as VecPackable>::VecReader: Clone,
{
    type Writer = <T as VecPackable>::VecWriter;
    type Reader = <T as VecPackable>::VecReader;

    fn type_desc() -> TypeDesc {
        TypeDesc::vec(T::type_desc())
    }

    // One allocation plus a contiguous copy when the elements are
    // shallow, so cheapness is inherited from the element type.
    const CHEAP_TO_CLONE: bool = T::CHEAP_TO_CLONE;

    /// `write_vec` always fronts the blob with a 20-byte header (the inner's
    /// or `NO_BOUNDS_HEADER`), so the wrapper's own prefix contract holds
    /// for every element type.
    const HAS_BOUNDS_HEADER: bool = true;

    fn write(data: Vec<Vec<T>>, float_round: u32, time_round: chrono::Duration) -> anyhow::Result<Vec<u8>> {
        let mut writer = <T as VecPackable>::VecWriter::default();
        for v in data {
            T::pack_vec(v, &mut writer);
        }
        let mut out = Vec::new();
        T::write_vec(writer, float_round, time_round, &mut out)?;
        Ok(out)
    }

    fn read(src: &mut Cursor<&[u8]>, float_round: u32, time_round: chrono::Duration) -> anyhow::Result<Self::Reader> {
        T::read_vec(src, float_round, time_round)
    }

    fn reader_len(reader: &mut Self::Reader) -> Result<usize> {
        <T as VecPackable>::reader_len(reader)
    }

    fn get(reader: &mut Self::Reader, index: usize) -> Result<Option<Self>> {
        T::get_vec(reader, index)
    }

    /// The hoisted inner header answers for the whole column: rows match
    /// only through their elements, so an excluded element domain rules out
    /// every row (empty lists never match either).
    fn metadata_excludes(compressed: &[u8], filter: &Filter) -> bool {
        T::metadata_excludes(compressed, filter)
    }

    /// Project the surviving rows' inner spans onto the flat element stream,
    /// gather every element once through the inner column's own typed loop,
    /// and move the owned elements into rows instead of cloning them
    /// element by element like `get` does.
    fn gather(reader: &mut Self::Reader, mask: &FilterMask, out: &mut Vec<Self>) -> Result<()>
    where
        Self: Default,
    {
        T::gather_vec(reader, mask, out)
    }
}

impl<T: VecPackable + PcoFilter> PcoFilter for Vec<T>
where
    <T as VecPackable>::VecWriter: Default,
    <T as VecPackable>::VecReader: Clone,
{
    fn filter_bulk(reader: &mut Self::Reader, _field: usize, filter: &Filter, matches: &mut FilterMask) -> Result<()> {
        T::filter_vec(reader, filter, matches)?;
        Ok(())
    }

    fn filter_match(value: &Self, filter: &Filter) -> bool {
        value.iter().any(|elem| T::filter_vec_match(elem, filter))
    }

    fn filter_nested(
        reader: &mut Self::Reader, path: &[usize], filter: &Filter, matches: &mut FilterMask,
    ) -> Result<()> {
        T::filter_vec_nested(reader, path, filter, matches)?;
        Ok(())
    }

    fn resolve_filter(path: &str, json: &serde_json::Value) -> ::anyhow::Result<ResolvedFilter> {
        T::resolve_filter(path, json)
    }
}

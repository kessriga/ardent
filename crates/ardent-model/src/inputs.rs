use crate::ValueType;

/// Select an explicit default before consulting the declared type.
pub fn default_value<T: ValueType + ?Sized>(
    kind: &T,
    explicit: Option<T::Repr>,
) -> Option<T::Repr> {
    explicit.or_else(|| kind.intrinsic_default())
}

/// Merge present lists in order. The caller supplies typed identity and can reject an invalid item.
/// No lists means absence, while one empty list yields a present empty value.
pub fn union<T, E>(
    lists: impl IntoIterator<Item = impl IntoIterator<Item = T>>,
    mut distinct: impl FnMut(&[T], &T) -> Result<bool, E>,
) -> Result<Option<Vec<T>>, E> {
    let mut result = None;
    for list in lists {
        let values = result.get_or_insert_with(Vec::new);
        for item in list {
            if distinct(values, &item)? {
                values.push(item);
            }
        }
    }
    Ok(result)
}

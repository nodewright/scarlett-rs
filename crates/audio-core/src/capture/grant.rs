#[cfg(creusot)]
use creusot_std::prelude::*;

/// Copy an admitted payload into the grant in FIFO order. Return the two
/// unused suffixes for the next packet. The caller has checked that the
/// complete payload fits across the spans.
#[cfg_attr(creusot, requires(payload@.len() <= first@.len() + second@.len()))]
#[cfg_attr(creusot, ensures({
    let n = payload@.len().min(first@.len());
    result.0@ == first@[n..] && result.1@ == second@[payload@.len() - n..]
}))]
#[cfg_attr(creusot, ensures({
    let n = payload@.len().min(first@.len());
    (^first)@ == payload@[..n].concat((^result.0)@) &&
    (^second)@ == payload@[n..].concat((^result.1)@)
}))]
pub(super) fn copy_payload<'a>(
    payload: &[u8],
    first: &'a mut [u8],
    second: &'a mut [u8],
) -> (&'a mut [u8], &'a mut [u8]) {
    let (leading, wrapped) = payload.split_at(payload.len().min(first.len()));
    let (destination, remaining_first) = first.split_at_mut(leading.len());
    let (wrap_destination, remaining_second) = second.split_at_mut(wrapped.len());
    destination.copy_from_slice(leading);
    wrap_destination.copy_from_slice(wrapped);
    (remaining_first, remaining_second)
}

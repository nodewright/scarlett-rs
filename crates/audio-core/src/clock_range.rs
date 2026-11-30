use super::{little_endian_u32, solo_rate_supported};

#[cfg(creusot)]
use creusot_std::prelude::*;

#[cfg(creusot)]
#[logic(open(self))]
fn word(bytes: Seq<u8>, at: Int) -> Int {
    pearlite! { bytes[at]@ + 256 * bytes[at + 1]@ + 65536 * bytes[at + 2]@ + 16777216 * bytes[at + 3]@ }
}

#[cfg(creusot)]
#[logic(open(self))]
fn frame_ok(bytes: Seq<u8>, count: Int) -> bool {
    pearlite! { 0 < count && bytes.len() == 2 + 12 * count && bytes.len() <= 65535 &&
    bytes[0]@ + 256 * bytes[1]@ == count }
}

#[cfg(creusot)]
#[logic(open(self))]
fn valid_row(bytes: Seq<u8>, i: Int) -> bool {
    pearlite! {
        let at = 2 + 12 * i;
        let min = word(bytes, at);
        let max = word(bytes, at + 4);
        let step = word(bytes, at + 8);
        (i == 0 || word(bytes, at - 12 + 4) < min) &&
            ((min == max && step == 0) || (min < max && step > 0 && (max - min) % step == 0))
    }
}

#[cfg(creusot)]
#[logic(open(self))]
fn hits(bytes: Seq<u8>, i: Int, hz: Int) -> bool {
    pearlite! {
        let at = 2 + 12 * i;
        let min = word(bytes, at);
        let max = word(bytes, at + 4);
        let step = word(bytes, at + 8);
        min <= hz && hz <= max && (hz == min || (step > 0 && (hz - min) % step == 0))
    }
}

#[cfg_attr(creusot, requires(at@ + 4 <= bytes@.len()))]
#[cfg_attr(creusot, ensures(result@ == word(bytes@, at@)))]
fn frequency_word(bytes: &[u8], at: usize) -> u32 {
    little_endian_u32([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg_attr(creusot, ensures(result == frame_ok(reply@, count@)))]
fn complete_table(count: u16, reply: &[u8]) -> bool {
    count != 0
        && count <= (u16::MAX - 2) / 12
        && reply.len() == usize::from(2 + 12 * count)
        && u16::from(reply[0]) + 256 * u16::from(reply[1]) == count
}

#[cfg_attr(creusot, requires(14 + 12*i@ <= reply@.len()))]
#[cfg_attr(creusot, requires(i@ == 0 || previous_max@ == word(reply@, 6 + 12*(i@-1))))]
#[cfg_attr(creusot, ensures((result != None) == valid_row(reply@, i@)))]
#[cfg_attr(creusot, ensures(match result {
    Some((max, yes)) => max@ == word(reply@, 6 + 12*i@) && yes == hits(reply@, i@, hz@),
    None => true,
}))]
fn check_subrange(reply: &[u8], i: usize, previous_max: u32, hz: u32) -> Option<(u32, bool)> {
    let at = 2 + 12 * i;
    let min = frequency_word(reply, at);
    let max = frequency_word(reply, at + 4);
    let step = frequency_word(reply, at + 8);
    if (i != 0 && previous_max >= min) || min > max {
        return None;
    }
    if min == max {
        return if step == 0 {
            Some((max, hz == min))
        } else {
            None
        };
    }
    if step == 0 || !(max - min).is_multiple_of(step) {
        return None;
    }
    Some((
        max,
        min <= hz && hz <= max && (hz - min).is_multiple_of(step),
    ))
}

/// Does the source advertise `hz` at one of the six Solo rates? Supply the
/// probed count and bytes actually received from the matching second transfer.
/// `None` means the table is incomplete or unusable; `Some(false)` means a
/// complete table did not advertise that Solo rate. Validate even rows after a
/// match, including their ordering and whether each step reaches its maximum.
#[must_use]
#[cfg_attr(creusot, ensures((result != None) == (frame_ok(reply@, probed_count@) &&
    (forall<i> 0 <= i && i < probed_count@ ==> valid_row(reply@, i)))))]
#[cfg_attr(creusot, ensures(match result {
    Some(yes) => yes == ((hz@ == 44100 || hz@ == 48000 || hz@ == 88200 || hz@ == 96000 ||
        hz@ == 176400 || hz@ == 192000) && (exists<i> 0 <= i && i < probed_count@ && hits(reply@, i, hz@))),
    None => true,
}))]
pub fn solo_clock_range_supports(probed_count: u16, reply: &[u8], hz: u32) -> Option<bool> {
    if !complete_table(probed_count, reply) {
        return None;
    }
    let mut found = false;
    let mut previous_max = 0;
    let mut i = 0;
    #[cfg_attr(creusot, invariant(i@ <= probed_count@))]
    #[cfg_attr(creusot, invariant(i@ == 0 || previous_max@ == word(reply@, 6 + 12*(i@-1))))]
    #[cfg_attr(creusot, invariant(forall<j> 0 <= j && j < i@ ==> valid_row(reply@, j)))]
    #[cfg_attr(creusot, invariant(found == (exists<j> 0 <= j && j < i@ && hits(reply@, j, hz@))))]
    #[cfg_attr(creusot, variant(probed_count@ - i@))]
    while i < usize::from(probed_count) {
        let (max, contains) = check_subrange(reply, i, previous_max, hz)?;
        found |= contains;
        previous_max = max;
        i += 1;
    }
    Some(found && solo_rate_supported(hz))
}

#[cfg(kani)]
mod proofs {
    use super::{complete_table, solo_clock_range_supports};

    #[kani::proof]
    fn range_frame_matches_probe_and_usb_limit() {
        let count: u16 = kani::any();
        let reply = kani::arbitrary::any_slice_ref_unbounded::<u8>();
        let size = 2 + 12 * usize::from(count);
        let valid = count != 0
            && size <= 65_535
            && reply.len() == size
            && u16::from_le_bytes([reply[0], reply[1]]) == count;
        kani::assert(
            complete_table(count, reply) == valid,
            "exact count echo and bounded full length",
        );
        kani::cover!(count == 5461 && valid);
        kani::cover!(count == 5462 && !valid && reply.len() == size);
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn range_membership_checks_even_the_row_after_a_hit() {
        let first: u32 = kani::any();
        let min: u32 = kani::any();
        let max: u32 = kani::any();
        let stepped: bool = kani::any();
        let step: u32 = if stepped { 4 } else { 0 };
        let hz: u32 = kani::any();
        let mut reply = [0; 26];
        reply[0] = 2;
        reply[2..6].copy_from_slice(&first.to_le_bytes());
        reply[6..10].copy_from_slice(&first.to_le_bytes());
        reply[14..18].copy_from_slice(&min.to_le_bytes());
        reply[18..22].copy_from_slice(&max.to_le_bytes());
        reply[22..26].copy_from_slice(&step.to_le_bytes());
        let result = solo_clock_range_supports(2, &reply, hz);
        // A four-hertz grid has the same low two bits at every member.
        let valid = first < min
            && if stepped {
                min < max && min & 3 == max & 3
            } else {
                min == max
            };
        let advertised = hz == first || (min <= hz && hz <= max && hz & 3 == min & 3);
        let profile = matches!(hz, 44_100 | 48_000 | 88_200 | 96_000 | 176_400 | 192_000);
        kani::assert(
            result == valid.then_some(profile && advertised),
            "qualify the complete table before reporting a supported Solo rate",
        );
        kani::cover!(result == Some(true) && stepped && min < hz && hz < max);
        kani::cover!(result == Some(false) && profile && min < hz && hz < max);
        kani::cover!(result.is_none() && first == hz && profile && min > max);
    }
}

use super::{
    ProbeInterfaces, ProbeTransport, SoloInterfaceClaims, SoloWithPrivateCard,
    release_quiescent_siblings,
};

/// Sleepable ALSA operations on a private card. Its PCM children belong to
/// the card; there is no independently owned PCM handle to release.
pub trait PrivatePcmBackend {
    /// The unpublished card allocated on this attachment.
    type Card;
    /// Original PCM allocation or setup error.
    type PcmError;

    /// Create a normal PCM with the requested device number and substream
    /// counts. Retain any needed child reference in the same card. Do not
    /// register the card, install a client or start I/O.
    ///
    /// # Errors
    /// On failure any surviving child must already belong to `card`.
    fn new_pcm(
        &mut self,
        card: &mut Self::Card,
        device: u8,
        playback: u8,
        capture: u8,
    ) -> Result<(), Self::PcmError>;

    /// Synchronously free this unregistered card and all attached children.
    fn free_card(&mut self, card: Self::Card);
}

/// Unpublished card holding PCM 0 and both private substreams. Operators,
/// registration and stream readiness are separate stages.
#[derive(Debug)]
#[must_use]
pub struct SoloWithDuplexPcm<C, Card> {
    /// Validated targets and retained interface receipts.
    pub interfaces: SoloInterfaceClaims<C>,
    /// Previously observed firmware value.
    pub firmware: u32,
    /// Sole owner of the prepared PCM.
    pub card: Card,
}

impl<C, Card> SoloWithPrivateCard<C, Card> {
    /// Prepare PCM 0 with one playback and one capture substream before
    /// publication. Supply the same serialized, powered backend that allocated
    /// the card; only the probe receiver may have I/O outstanding.
    ///
    /// # Errors
    /// Preserve the first PCM error. Join the receiver, free the unpublished
    /// card and its children, then release the siblings in reverse order.
    /// Hold no lock required by the join, card free or nested disconnect.
    pub fn prepare_duplex_pcm<B>(
        mut self,
        backend: &mut B,
    ) -> Result<SoloWithDuplexPcm<C, Card>, B::PcmError>
    where
        B: ProbeInterfaces<Claim = C> + ProbeTransport + PrivatePcmBackend<Card = Card>,
    {
        if let Err(error) = backend.new_pcm(&mut self.card, 0, 1, 1) {
            backend.stop_ack_and_join();
            backend.free_card(self.card);
            release_quiescent_siblings(self.interfaces, backend);
            return Err(error);
        }
        Ok(SoloWithDuplexPcm {
            interfaces: self.interfaces,
            firmware: self.firmware,
            card: self.card,
        })
    }
}

#[cfg(kani)]
mod proofs;

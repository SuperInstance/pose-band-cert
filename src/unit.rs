//! The closed unit table.
//!
//! `honest_core::Cert::unit` is a `&'static str`, so a unit that a band
//! declares as data has to come from a table this crate fixes. Every entry
//! names both the unit and the fixed-point width it is read at, because a
//! certificate that carries `"q16-deg"` and a stream that declares 12
//! fraction bits would describe two different quantities.

/// One entry of the closed unit table: a name and the fixed-point width a
/// stream must declare to be read in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Unit {
    name: &'static str,
    frac_bits: u8,
}

impl Unit {
    /// Q8 degrees.
    pub const Q8_DEG: Unit = Unit {
        name: "q8-deg",
        frac_bits: 8,
    };
    /// Q8 millimetres.
    pub const Q8_MM: Unit = Unit {
        name: "q8-mm",
        frac_bits: 8,
    };
    /// Q8 unlabelled file units.
    pub const Q8_UNIT: Unit = Unit {
        name: "q8-unit",
        frac_bits: 8,
    };
    /// Q16 degrees.
    pub const Q16_DEG: Unit = Unit {
        name: "q16-deg",
        frac_bits: 16,
    };
    /// Q16 millimetres.
    pub const Q16_MM: Unit = Unit {
        name: "q16-mm",
        frac_bits: 16,
    };
    /// Q16 unlabelled file units.
    pub const Q16_UNIT: Unit = Unit {
        name: "q16-unit",
        frac_bits: 16,
    };
    /// Q24 degrees.
    pub const Q24_DEG: Unit = Unit {
        name: "q24-deg",
        frac_bits: 24,
    };
    /// Q24 millimetres.
    pub const Q24_MM: Unit = Unit {
        name: "q24-mm",
        frac_bits: 24,
    };
    /// Q24 unlabelled file units.
    pub const Q24_UNIT: Unit = Unit {
        name: "q24-unit",
        frac_bits: 24,
    };

    /// Every unit of the table, in table order.
    pub const ALL: [Unit; 9] = [
        Self::Q8_DEG,
        Self::Q8_MM,
        Self::Q8_UNIT,
        Self::Q16_DEG,
        Self::Q16_MM,
        Self::Q16_UNIT,
        Self::Q24_DEG,
        Self::Q24_MM,
        Self::Q24_UNIT,
    ];

    /// The unit a name names, if the table holds it.
    pub fn from_name(name: &str) -> Option<Unit> {
        Self::ALL.iter().copied().find(|u| u.name == name)
    }

    /// The unit's name, as a band declares it and as a certificate carries it.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The fixed-point width a stream must declare to be read in this unit.
    pub const fn frac_bits(&self) -> u8 {
        self.frac_bits
    }

    /// The unit's position in the table, which orders certificates.
    pub fn index(&self) -> usize {
        Self::ALL
            .iter()
            .position(|u| u.name == self.name)
            .unwrap_or(usize::MAX)
    }
}

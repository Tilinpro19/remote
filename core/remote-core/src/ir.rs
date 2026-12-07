use crate::domain::RemoteError;

/// Señal infrarroja lista para transmitir (frecuencia portadora + pulsos alternos mark/space en µs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrSignal {
    pub frequency_hz: u32,
    pub pattern_us: Vec<u32>,
}

/// Codifica protocolo NEC (38 kHz, 32 bits: device, subdevice/inv, function, inv).
pub fn encode_nec(device: u16, subdevice: i32, function: u8) -> IrSignal {
    let sub: u8 = if subdevice < 0 {
        !(device as u8)
    } else {
        subdevice as u8
    };
    let dev = device as u8;
    let inv_func = !function;
    let frame: u32 = (dev as u32)
        | ((sub as u32) << 8)
        | ((function as u32) << 16)
        | ((inv_func as u32) << 24);

    let mut pattern = Vec::with_capacity(68);
    pattern.push(9000);
    pattern.push(4500);
    for bit in 0..32 {
        pattern.push(562);
        if (frame >> bit) & 1 == 1 {
            pattern.push(1687);
        } else {
            pattern.push(562);
        }
    }
    pattern.push(562);
    pattern.push(40000);
    IrSignal {
        frequency_hz: 38_000,
        pattern_us: pattern,
    }
}

/// Codifica protocolo Samsung32 (38 kHz, cabecera 4500/4500 µs).
pub fn encode_samsung(device: u8, subdevice: u8, function: u8) -> IrSignal {
    let frame: u32 = (device as u32)
        | ((subdevice as u32) << 8)
        | ((function as u32) << 16)
        | (((!function) as u32) << 24);

    let mut pattern = Vec::with_capacity(68);
    pattern.push(4500);
    pattern.push(4500);
    for bit in 0..32 {
        pattern.push(560);
        if (frame >> bit) & 1 == 1 {
            pattern.push(1690);
        } else {
            pattern.push(560);
        }
    }
    pattern.push(560);
    pattern.push(46000);
    IrSignal {
        frequency_hz: 38_000,
        pattern_us: pattern,
    }
}

/// Codifica Sony SIRC (40 kHz, 12/15/20 bits, repetido 3 veces según especificación Sony).
pub fn encode_sony(bits: u8, device: u16, subdevice: i32, function: u8) -> IrSignal {
    let mut one_frame = Vec::with_capacity((bits as usize) * 2 + 2);
    one_frame.push(2400);
    one_frame.push(600);

    let payload: u32 = match bits {
        12 => ((function & 0x7F) as u32) | (((device & 0x1F) as u32) << 7),
        15 => ((function & 0x7F) as u32) | (((device & 0xFF) as u32) << 7),
        _ => {
            let ext = if subdevice < 0 { 0 } else { (subdevice as u32) & 0xFF };
            ((function & 0x7F) as u32) | (((device & 0x1F) as u32) << 7) | (ext << 12)
        }
    };

    let count = if bits == 12 || bits == 15 { bits } else { 20 };
    for i in 0..count {
        if (payload >> i) & 1 == 1 {
            one_frame.push(1200);
        } else {
            one_frame.push(600);
        }
        one_frame.push(600);
    }

    let frame_us: u32 = one_frame.iter().sum();
    let gap = 45_000u32.saturating_sub(frame_us).max(10_000);
    if let Some(last) = one_frame.last_mut() {
        *last += gap;
    }

    let mut pattern = Vec::with_capacity(one_frame.len() * 3);
    for _ in 0..3 {
        pattern.extend_from_slice(&one_frame);
    }

    IrSignal {
        frequency_hz: 40_000,
        pattern_us: pattern,
    }
}

/// Parsea una cadena Pronto Hex (`0000 006D ...`) a frecuencia en Hz y tiempos en microsegundos.
pub fn parse_pronto_hex(pronto: &str) -> Result<IrSignal, RemoteError> {
    let words: Vec<u16> = pronto
        .split_whitespace()
        .map(|w| u16::from_str_radix(w, 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| RemoteError::Protocol("Pronto Hex contiene tokens no hexadecimales".into()))?;

    if words.len() < 6 || words[0] != 0x0000 || words[1] == 0 {
        return Err(RemoteError::Protocol("Cabecera Pronto Hex inválida".into()));
    }

    let carrier_cycles = words[1] as f64;
    let frequency_hz = (1_000_000.0 / (carrier_cycles * 0.241246)).round() as u32;
    let period_us = 1_000_000.0 / (frequency_hz as f64);

    let seq1_pairs = words[2] as usize;
    let seq2_pairs = words[3] as usize;
    let expected = 4 + (seq1_pairs + seq2_pairs) * 2;
    if words.len() < expected {
        return Err(RemoteError::Protocol("Pronto Hex truncado".into()));
    }

    let pattern_us: Vec<u32> = words[4..expected]
        .iter()
        .map(|&cycles| ((cycles as f64) * period_us).round().max(1.0) as u32)
        .collect();

    Ok(IrSignal {
        frequency_hz,
        pattern_us,
    })
}

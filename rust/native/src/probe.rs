use crate::av1::{Av1Error, AvifInfo};

const ALPHA_AUX_URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha";

#[derive(Clone, Copy, Debug)]
enum IpcoProp {
    Ispe { width: u32, height: u32 },
    Pixi(u8),
    Av1C(u8),
    AlphaAuxC,
    Other,
}

fn invalid(msg: impl Into<String>) -> Av1Error {
    Av1Error::InvalidAvif(msg.into())
}

struct IsoBox<'a> {
    box_type: [u8; 4],
    payload: &'a [u8],
    rest: &'a [u8],
}

fn next_box(buf: &[u8]) -> Result<Option<IsoBox<'_>>, Av1Error> {
    if buf.is_empty() {
        return Ok(None);
    }
    if buf.len() < 8 {
        return Err(invalid("truncated ISOBMFF box header"));
    }

    let size32 = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let box_type = [buf[4], buf[5], buf[6], buf[7]];

    let (header_len, box_len) = match size32 {
        0 => (8usize, buf.len()),
        1 => {
            if buf.len() < 16 {
                return Err(invalid("truncated 64-bit ISOBMFF box header"));
            }
            let size64 = u64::from_be_bytes([
                buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15],
            ]);
            let len = usize::try_from(size64).map_err(|_| invalid("ISOBMFF box size overflow"))?;
            if len < 16 {
                return Err(invalid("invalid 64-bit ISOBMFF box size"));
            }
            (16usize, len)
        }
        2..=7 => return Err(invalid("invalid ISOBMFF box size")),
        n => (8usize, n as usize),
    };

    if box_len > buf.len() {
        return Err(invalid("truncated ISOBMFF box payload"));
    }

    let payload_start = if box_type == *b"uuid" {
        if box_len < header_len + 16 {
            return Err(invalid("truncated ISOBMFF uuid box"));
        }
        header_len + 16
    } else {
        header_len
    };

    Ok(Some(IsoBox {
        box_type,
        payload: &buf[payload_start..box_len],
        rest: &buf[box_len..],
    }))
}

fn is_avif_brand(brand: &[u8; 4]) -> bool {
    brand == b"avif" || brand == b"avis"
}

fn parse_ftyp(payload: &[u8]) -> Result<bool, Av1Error> {
    if payload.len() < 8 {
        return Err(invalid("truncated ftyp box"));
    }
    let major: [u8; 4] = [payload[0], payload[1], payload[2], payload[3]];
    if is_avif_brand(&major) {
        return Ok(true);
    }
    let (compat, _) = payload[8..].as_chunks::<4>();
    Ok(compat.iter().any(is_avif_brand))
}

fn parse_pitm(payload: &[u8]) -> Result<u32, Av1Error> {
    if payload.len() < 4 {
        return Err(invalid("truncated pitm box"));
    }
    let version = payload[0];
    if version == 0 {
        if payload.len() < 6 {
            return Err(invalid("truncated pitm v0 box"));
        }
        Ok(u32::from(u16::from_be_bytes([payload[4], payload[5]])))
    } else {
        if payload.len() < 8 {
            return Err(invalid("truncated pitm v1 box"));
        }
        Ok(u32::from_be_bytes([
            payload[4], payload[5], payload[6], payload[7],
        ]))
    }
}

fn parse_ipco(mut payload: &[u8]) -> Result<Vec<IpcoProp>, Av1Error> {
    let mut props = Vec::new();
    while let Some(IsoBox {
        box_type,
        payload: body,
        rest,
    }) = next_box(payload)?
    {
        payload = rest;
        let prop = match &box_type {
            b"ispe" => {
                if body.len() < 12 {
                    return Err(invalid("truncated ispe box"));
                }
                let width = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                let height = u32::from_be_bytes([body[8], body[9], body[10], body[11]]);
                IpcoProp::Ispe { width, height }
            }
            b"pixi" => {
                if body.len() < 5 {
                    return Err(invalid("truncated pixi box"));
                }
                let channels = usize::from(body[4]);
                if channels == 0 || body.len() < 5 + channels {
                    return Err(invalid("invalid pixi box"));
                }
                IpcoProp::Pixi(body[5])
            }
            b"av1C" => {
                if body.len() < 4 || body[0] != 0x81 {
                    IpcoProp::Other
                } else {
                    let high_bitdepth = (body[2] >> 6) & 1 != 0;
                    let twelve_bit = (body[2] >> 5) & 1 != 0;
                    let depth = if !high_bitdepth {
                        8
                    } else if twelve_bit {
                        12
                    } else {
                        10
                    };
                    IpcoProp::Av1C(depth)
                }
            }
            b"auxC" => {
                if body.len() < 4 {
                    return Err(invalid("truncated auxC box"));
                }
                let urn_bytes = &body[4..];
                let urn = match urn_bytes.iter().position(|&b| b == 0) {
                    Some(end) => &urn_bytes[..end],
                    None => urn_bytes,
                };
                if urn == ALPHA_AUX_URN {
                    IpcoProp::AlphaAuxC
                } else {
                    IpcoProp::Other
                }
            }
            _ => IpcoProp::Other,
        };
        props.push(prop);
    }
    Ok(props)
}

fn parse_ipma(payload: &[u8]) -> Result<Vec<(u32, Vec<usize>)>, Av1Error> {
    if payload.len() < 8 {
        return Err(invalid("truncated ipma box"));
    }
    let version = payload[0];
    let flags = u32::from_be_bytes([0, payload[1], payload[2], payload[3]]);
    let entry_count = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]);
    let large_prop_idx = (flags & 1) != 0;

    let mut pos = 8usize;
    let mut entries = Vec::new();
    for _ in 0..entry_count {
        let item_id = if version < 1 {
            if pos + 2 > payload.len() {
                return Err(invalid("truncated ipma entry"));
            }
            let id = u32::from(u16::from_be_bytes([payload[pos], payload[pos + 1]]));
            pos += 2;
            id
        } else {
            if pos + 4 > payload.len() {
                return Err(invalid("truncated ipma entry"));
            }
            let id = u32::from_be_bytes([
                payload[pos],
                payload[pos + 1],
                payload[pos + 2],
                payload[pos + 3],
            ]);
            pos += 4;
            id
        };

        if pos >= payload.len() {
            return Err(invalid("truncated ipma association count"));
        }
        let assoc_count = usize::from(payload[pos]);
        pos += 1;

        let mut indices = Vec::with_capacity(assoc_count);
        for _ in 0..assoc_count {
            let prop_idx = if large_prop_idx {
                if pos + 2 > payload.len() {
                    return Err(invalid("truncated ipma association"));
                }
                let raw = u16::from_be_bytes([payload[pos], payload[pos + 1]]);
                pos += 2;
                usize::from(raw & 0x7FFF)
            } else {
                if pos >= payload.len() {
                    return Err(invalid("truncated ipma association"));
                }
                let raw = payload[pos];
                pos += 1;
                usize::from(raw & 0x7F)
            };
            if prop_idx > 0 {
                indices.push(prop_idx);
            }
        }
        entries.push((item_id, indices));
    }
    Ok(entries)
}

fn parse_meta(payload: &[u8]) -> Result<AvifInfo, Av1Error> {
    if payload.len() < 4 {
        return Err(invalid("truncated meta box"));
    }

    let mut primary_item: Option<u32> = None;
    let mut props: Vec<IpcoProp> = Vec::new();
    let mut associations: Vec<(u32, Vec<usize>)> = Vec::new();

    let mut cursor = &payload[4..];
    while let Some(IsoBox {
        box_type,
        payload: body,
        rest,
    }) = next_box(cursor)?
    {
        cursor = rest;
        match &box_type {
            b"pitm" => {
                primary_item = Some(parse_pitm(body)?);
            }
            b"iprp" => {
                let mut iprp_cursor = body;
                while let Some(IsoBox {
                    box_type: sub_type,
                    payload: sub_body,
                    rest: sub_rest,
                }) = next_box(iprp_cursor)?
                {
                    iprp_cursor = sub_rest;
                    match &sub_type {
                        b"ipco" => {
                            props = parse_ipco(sub_body)?;
                        }
                        b"ipma" => {
                            associations.extend(parse_ipma(sub_body)?);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    let mut dims: Option<(u32, u32)> = None;
    let mut pixi_depth: Option<u8> = None;
    let mut av1c_depth: Option<u8> = None;

    if let Some(pid) = primary_item {
        for (item_id, indices) in &associations {
            if *item_id != pid {
                continue;
            }
            for &idx in indices {
                let Some(prop) = props.get(idx - 1) else {
                    continue;
                };
                match *prop {
                    IpcoProp::Ispe { width, height } if dims.is_none() => {
                        dims = Some((width, height));
                    }
                    IpcoProp::Pixi(d) if pixi_depth.is_none() && d > 0 => {
                        pixi_depth = Some(d);
                    }
                    IpcoProp::Av1C(d) if av1c_depth.is_none() && d > 0 => {
                        av1c_depth = Some(d);
                    }
                    _ => {}
                }
            }
        }
    }

    for prop in &props {
        match *prop {
            IpcoProp::Ispe { width, height } if dims.is_none() => {
                dims = Some((width, height));
            }
            IpcoProp::Pixi(d) if pixi_depth.is_none() && d > 0 => {
                pixi_depth = Some(d);
            }
            IpcoProp::Av1C(d) if av1c_depth.is_none() && d > 0 => {
                av1c_depth = Some(d);
            }
            _ => {}
        }
    }

    let Some((width, height)) = dims else {
        return Err(invalid("missing ispe image dimensions"));
    };
    if width == 0 || height == 0 {
        return Err(invalid("invalid zero image dimensions in ispe"));
    }

    let Some(bit_depth) = pixi_depth.or(av1c_depth) else {
        return Err(invalid("missing bit depth metadata (pixi/av1C)"));
    };

    let has_alpha = if associations.is_empty() {
        props.iter().any(|p| matches!(p, IpcoProp::AlphaAuxC))
    } else {
        associations.iter().any(|(_, indices)| {
            indices
                .iter()
                .any(|&idx| matches!(props.get(idx - 1), Some(IpcoProp::AlphaAuxC)))
        })
    };

    Ok(AvifInfo {
        width,
        height,
        has_alpha,
        bit_depth,
    })
}

pub fn probe_avif(mut data: &[u8]) -> Result<AvifInfo, Av1Error> {
    if data.is_empty() {
        return Err(invalid("empty input"));
    }

    let mut has_avif_ftyp = false;
    let mut info: Option<AvifInfo> = None;

    while let Some(IsoBox {
        box_type,
        payload: body,
        rest,
    }) = next_box(data)?
    {
        data = rest;
        match &box_type {
            b"ftyp" => {
                if !parse_ftyp(body)? {
                    return Err(invalid("not an AVIF file (missing avif brand in ftyp)"));
                }
                has_avif_ftyp = true;
            }
            b"meta" => {
                info = Some(parse_meta(body)?);
            }
            _ => {}
        }
        if has_avif_ftyp && info.is_some() {
            break;
        }
    }

    if !has_avif_ftyp {
        return Err(invalid("not an AVIF file (missing avif brand in ftyp)"));
    }
    let Some(probed) = info else {
        return Err(invalid("missing meta box"));
    };
    Ok(probed)
}

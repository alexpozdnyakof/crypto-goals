use base64::Engine;
use sha2::{Digest, Sha256};

const WALLET_V4R2_CODE_B64: &str = "te6cckECFAEAAtQAART/APSkE/S88sgLAQIBIAIDAgFIBAUE+PKDCNcYINMf0x/THwL4I7vyZO1E0NMf0x/T//QE0VFDuvKhUVG68qIF+QFUEGT5EPKj+AAkpMjLH1JAyx9SMMv/UhD0AMntVPgPAdMHIcAAn2xRkyDXSpbTB9QC+wDoMOAhwAHjACHAAuMAAcADkTDjDQOkyMsfEssfy/8QERITAubQAdDTAyFxsJJfBOAi10nBIJJfBOAC0x8hghBwbHVnvSKCEGRzdHK9sJJfBeAD+kAwIPpEAcjKB8v/ydDtRNCBAUDXIfQEMFyBAQj0Cm+hMbOSXwfgBdM/yCWCEHBsdWe6kjgw4w0DghBkc3RyupJfBuMNBgcCASAICQB4AfoA9AQw+CdvIjBQCqEhvvLgUIIQcGx1Z4MesXCAGFAEywUmzxZY+gIZ9ADLaRfLH1Jgyz8gyYBA+wAGAIpQBIEBCPRZMO1E0IEBQNcgyAHPFvQAye1UAXKwjiOCEGRzdHKDHrFwgBhQBcsFUAPPFiP6AhPLassfyz/JgED7AJJfA+ICASAKCwBZvSQrb2omhAgKBrkPoCGEcNQICEekk30pkQzmkD6f+YN4EoAbeBAUiYcVnzGEAgFYDA0AEbjJftRNDXCx+AA9sp37UTQgQFA1yH0BDACyMoHy//J0AGBAQj0Cm+hMYAIBIA4PABmtznaiaEAga5Drhf/AABmvHfaiaEAQa5DrhY/AAG7SB/oA1NQi+QAFyMoHFcv/ydB3dIAYyMsFywIizxZQBfoCFMtrEszMyXP7AMhAFIEBCPRR8qcCAHCBAQjXGPoA0z/IVCBHgQEI9FHyp4IQbm90ZXB0gBjIywXLAlAGzxZQBPoCFMtqEssfyz/Jc/sAAgBsgQEI1xj6ANM/MFIkgQEI9Fnyp4IQZHN0cnB0gBjIywXLAlAFzxZQA/oCE8tqyx8Syz/Jc/sAAAr0AMntVGliJeU=";
const DEFAULT_WALLET_ID: u32 = 0x29a9_a317;

fn read_uint(buf: &[u8], pos: &mut usize, n: usize) -> Result<u64, String> {
    if *pos + n > buf.len() {
        return Err("unexpected end of BoC".into());
    }
    let mut v = 0u64;
    for _ in 0..n {
        v = (v << 8) | buf[*pos] as u64;
        *pos += 1;
    }
    Ok(v)
}

fn code_cell_hash() -> Result<[u8; 32], String> {
    let boc = base64::engine::general_purpose::STANDARD
        .decode(WALLET_V4R2_CODE_B64)
        .map_err(|e| e.to_string())?;
    if boc.len() < 10 || boc[0..4] != [0xb5, 0xee, 0x9c, 0x72] {
        return Err("bad BoC magic".into());
    }
    let mut pos = 4;
    let flags = boc[pos];
    pos += 1;
    let size = (flags & 7) as usize;
    let off_size = boc[pos] as usize;
    pos += 1;
    let cells_num = read_uint(&boc, &mut pos, size)? as usize;
    let roots_num = read_uint(&boc, &mut pos, size)? as usize;
    let _absent = read_uint(&boc, &mut pos, size)?;
    let _tot_size = read_uint(&boc, &mut pos, off_size)?;
    let _root_idx = read_uint(&boc, &mut pos, size)?;
    if roots_num != 1 || flags & 0x08 != 0 {
        return Err("unsupported BoC header".into());
    }

    let mut cells = Vec::with_capacity(cells_num);
    for _ in 0..cells_num {
        let d1 = boc[pos];
        let d2 = boc[pos + 1];
        pos += 2;
        if d1 >> 5 != 0 {
            return Err("exotic/levelled cells not expected in wallet code".into());
        }
        let data_len = ((d2 >> 1) + (d2 & 1)) as usize;
        let data = boc[pos..pos + data_len].to_vec();
        pos += data_len;
        let refs_count = (d1 & 7) as usize;
        let mut refs = Vec::with_capacity(refs_count);
        for _ in 0..refs_count {
            refs.push(read_uint(&boc, &mut pos, size)? as usize);
        }
        cells.push((d1, d2, data, refs));
    }

    let mut hashes = vec![[0u8; 32]; cells_num];
    for i in (0..cells_num).rev() {
        let (d1, d2, data, refs) = &cells[i];
        let mut h = Sha256::new();
        h.update([*d1, *d2]);
        h.update(data);
        for &r in refs {
            h.update(hashes[r]);
        }
        hashes[i] = h.finalize().into();
    }
    Ok(hashes[0])
}

pub fn wallet_v4r2_address(ed25519_pubkey: &[u8; 32]) -> Result<String, String> {
    let code_hash = code_cell_hash()?;

    let mut data = [0u8; 41];
    data[0..4].copy_from_slice(&0u32.to_be_bytes());
    data[4..8].copy_from_slice(&DEFAULT_WALLET_ID.to_be_bytes());
    data[8..40].copy_from_slice(ed25519_pubkey);
    data[40] = 0x80;

    let mut data_hasher = Sha256::new();
    data_hasher.update([0x00, 0x51]);
    data_hasher.update(data);
    let data_hash: [u8; 32] = data_hasher.finalize().into();

    let mut state_hasher = Sha256::new();
    state_hasher.update([0x02, 0x02, 0x36]);
    state_hasher.update(code_hash);
    state_hasher.update(data_hash);
    let state_hash: [u8; 32] = state_hasher.finalize().into();

    let mut buf = [0u8; 36];
    buf[0] = 0x51;
    buf[1] = 0;
    buf[2..34].copy_from_slice(&state_hash);
    let crc = crc16_xmodem(&buf[..34]);
    buf[34..36].copy_from_slice(&crc.to_be_bytes());
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf))
}

fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

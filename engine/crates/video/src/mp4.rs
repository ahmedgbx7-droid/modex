//! A one-track MP4 where every sample is a key frame.
fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend((size as u32).to_be_bytes());
    out.extend(kind);
    for p in parts {
        out.extend_from_slice(p);
    }
    out
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// `samples` are length-prefixed NAL units; `sps` and `pps` are bare NAL units.
pub fn write(width: u32, height: u32, fps: u32, sps: &[u8], pps: &[u8], samples: &[Vec<u8>]) -> Vec<u8> {
    const STEP: u32 = 1000;
    let count = samples.len() as u32;
    let (timescale, duration) = (fps * STEP, count * STEP);
    let matrix = words(&[0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]);

    let ftyp = boxed(b"ftyp", &[b"isom", &words(&[512]), b"isomavc1mp41"]);
    let data: Vec<&[u8]> = samples.iter().map(|s| s.as_slice()).collect();
    let mdat = boxed(b"mdat", &data);

    let mut config = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    config.extend((sps.len() as u16).to_be_bytes());
    config.extend_from_slice(sps);
    config.push(1);
    config.extend((pps.len() as u16).to_be_bytes());
    config.extend_from_slice(pps);
    let mut visual = vec![0; 6];
    visual.extend([0, 1]); // data reference
    visual.extend([0; 16]);
    visual.extend((width as u16).to_be_bytes());
    visual.extend((height as u16).to_be_bytes());
    visual.extend(words(&[0x48_0000, 0x48_0000, 0])); // 72 dpi
    visual.extend([0, 1]); // one frame per sample
    visual.extend([0; 32]); // compressor name
    visual.extend([0, 24, 0xff, 0xff]); // depth
    let avc1 = boxed(b"avc1", &[&visual, &boxed(b"avcC", &[&config])]);

    let mut sizes = words(&[0, 0, count]);
    sizes.extend(samples.iter().flat_map(|s| (s.len() as u32).to_be_bytes()));
    let stbl = boxed(b"stbl", &[
        &boxed(b"stsd", &[&words(&[0, 1]), &avc1]),
        &boxed(b"stts", &[&words(&[0, 1, count, STEP])]),
        &boxed(b"stsc", &[&words(&[0, 1, 1, count, 1])]),
        &boxed(b"stsz", &[&sizes]),
        // All samples form one chunk, just after ftyp and the mdat header.
        &boxed(b"stco", &[&words(&[0, 1, ftyp.len() as u32 + 8])]),
    ]);
    let url = boxed(b"url ", &[&words(&[1])]);
    let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&words(&[0, 1]), &url])]);
    let minf = boxed(b"minf", &[&boxed(b"vmhd", &[&words(&[1, 0, 0])]), &dinf, &stbl]);
    // Language "und".
    let mdhd = boxed(b"mdhd", &[&words(&[0, 0, 0, timescale, duration]), &[0x55, 0xc4, 0, 0]]);
    let hdlr = boxed(b"hdlr", &[&words(&[0, 0]), b"vide", &words(&[0, 0, 0]), b"video\0"]);
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    let tkhd = boxed(b"tkhd", &[
        &words(&[3, 0, 0, 1, 0, duration, 0, 0, 0, 0]),
        &matrix,
        &words(&[width << 16, height << 16]),
    ]);
    let trak = boxed(b"trak", &[&tkhd, &mdia]);
    let mut mvhd = words(&[0, 0, 0, timescale, duration, 0x1_0000]);
    mvhd.extend([1, 0]); // volume
    mvhd.extend([0; 10]);
    mvhd.extend_from_slice(&matrix);
    mvhd.extend([0; 24]);
    mvhd.extend(2u32.to_be_bytes()); // next track
    let moov = boxed(b"moov", &[&boxed(b"mvhd", &[&mvhd]), &trak]);

    [ftyp, mdat, moov].concat()
}

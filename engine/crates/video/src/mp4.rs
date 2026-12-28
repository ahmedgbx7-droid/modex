//! MP4 with a video track (key and P frames) and an optional 48 kHz stereo PCM track.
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
pub fn write(width: u32, height: u32, fps: u32, sps: &[u8], pps: &[u8], samples: &[Vec<u8>], keys: &[u32], audio: &[i16]) -> Vec<u8> {
    const STEP: u32 = 1000;
    let count = samples.len() as u32;
    let (timescale, duration) = (fps * STEP, count * STEP);
    let matrix = words(&[0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]);

    let ftyp = boxed(b"ftyp", &[b"isom", &words(&[512]), b"isomavc1mp41"]);
    let data: Vec<&[u8]> = samples.iter().map(|s| s.as_slice()).collect();
    let video_bytes: usize = data.iter().map(|s| s.len()).sum();
    let pcm: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut data = data;
    data.push(&pcm);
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
        &boxed(b"stss", &[&words(&[0, keys.len() as u32]), &words(keys)]),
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
    mvhd.extend(3u32.to_be_bytes()); // next track
    let sound = if audio.is_empty() {
        Vec::new()
    } else {
        let offset = ftyp.len() as u32 + 8 + video_bytes as u32;
        sound_track((audio.len() / 2) as u32, offset, timescale)
    };
    // The movie lasts as long as its longer track.
    let audio_length = (audio.len() as u64 / 2 * timescale as u64 / RATE as u64) as u32;
    mvhd[16..20].copy_from_slice(&duration.max(audio_length).to_be_bytes());
    let moov = boxed(b"moov", &[&boxed(b"mvhd", &[&mvhd]), &trak, &sound]);

    [ftyp, mdat, moov].concat()
}

const RATE: u32 = 48_000;

fn sound_track(frames: u32, offset: u32, movie_timescale: u32) -> Vec<u8> {
    let length = (frames as u64 * movie_timescale as u64 / RATE as u64) as u32;
    let mut entry = vec![0; 6];
    entry.extend([0, 1]); // data reference
    entry.extend([0; 8]);
    entry.extend([0, 2, 0, 16, 0, 0, 0, 0]); // stereo, 16 bit
    entry.extend((RATE << 16).to_be_bytes());
    let sowt = boxed(b"sowt", &[&entry]); // little-endian PCM
    let stbl = boxed(b"stbl", &[
        &boxed(b"stsd", &[&words(&[0, 1]), &sowt]),
        &boxed(b"stts", &[&words(&[0, 1, frames, 1])]),
        &boxed(b"stsc", &[&words(&[0, 1, 1, frames, 1])]),
        &boxed(b"stsz", &[&words(&[0, 4, frames])]),
        &boxed(b"stco", &[&words(&[0, 1, offset])]),
    ]);
    let url = boxed(b"url ", &[&words(&[1])]);
    let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&words(&[0, 1]), &url])]);
    let minf = boxed(b"minf", &[&boxed(b"smhd", &[&words(&[0, 0])]), &dinf, &stbl]);
    let mdhd = boxed(b"mdhd", &[&words(&[0, 0, 0, RATE, frames]), &[0x55, 0xc4, 0, 0]]);
    let hdlr = boxed(b"hdlr", &[&words(&[0, 0]), b"soun", &words(&[0, 0, 0]), b"audio\0"]);
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &minf]);
    let tkhd = boxed(b"tkhd", &[
        &words(&[3, 0, 0, 2, 0, length, 0, 0, 0, 0x0100_0000]),
        &words(&[0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000]),
        &words(&[0, 0]),
    ]);
    boxed(b"trak", &[&tkhd, &mdia])
}

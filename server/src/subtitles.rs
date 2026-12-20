//! Subtitle conversion to WebVTT.

use sable_encoding::{
    media_stream::{MediaStream, StreamKind},
    subtitles::{SrtParser, SubtitleFormat, SubtitleParser, convert_to_webvtt, decode},
};

/// Converts a sidecar file to WebVTT based on its extension.
pub fn to_vtt(bytes: &[u8], ext: &str) -> Option<String> {
    let format = SubtitleFormat::from_name(ext)?;
    if format == SubtitleFormat::Vtt {
        let text = decode(bytes);
        if !text.trim_start_matches('\u{feff}').starts_with("WEBVTT") {
            // Some tools drop the header; the cue syntax is otherwise the same as SRT.
            return Some(SrtParser.parse(&text).to_webvtt());
        }
    }
    Some(convert_to_webvtt(bytes, format))
}

/// Bitmap formats cannot be turned into text. Anything else is worth a try.
pub fn is_text_codec(codec: &str) -> bool {
    !MediaStream { kind: StreamKind::Subtitle, codec: Some(codec.into()), ..Default::default() }.is_image_subtitle()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_srt() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hello</i> <font color=\"red\">R&B</font>\r\n\r\n2\r\n00:01:00,5 --> 00:01:02,000 X1:1\r\n{\\an8}Line 1\r\n\r\nLine 2\r\n";
        assert_eq!(
            to_vtt(srt.as_bytes(), "srt").unwrap(),
            "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\n<i>Hello</i> R&amp;B\n\n00:01:00.500 --> 00:01:02.000\nLine 1\nLine 2\n\n"
        );
    }

    #[test]
    fn keeps_numeric_dialogue_and_drops_scripts() {
        let srt =
            "1\n00:00:01,000 --> 00:00:02,000\n42\n\n2\n00:00:02,000 --> 00:00:03,000\n<script>x</script> 1 < 2\n";
        let vtt = to_vtt(srt.as_bytes(), "srt").unwrap();
        assert!(vtt.contains("00:00:02.000\n42\n"), "{vtt}");
        assert!(!vtt.contains("<script") && vtt.contains("1 &lt; 2"), "{vtt}");
    }

    #[test]
    fn decodes_legacy_encodings() {
        let latin1 = b"1\n00:00:01,000 --> 00:00:02,000\nvoil\xe0\n";
        assert!(to_vtt(latin1, "srt").unwrap().contains("voilà"));
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nПривет, как дела?\n";
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(srt.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert!(to_vtt(&utf16, "srt").unwrap().contains("Привет"));
        // Not every legacy file is in a Western code page.
        let cyrillic = encoding_rs::WINDOWS_1251.encode(srt).0;
        assert!(to_vtt(&cyrillic, "srt").unwrap().contains("Привет, как дела?"));
    }

    #[test]
    fn converts_ass() {
        let ass = "[Script Info]\nTitle: x\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
            Dialogue: 0,0:00:05.00,0:00:06.50,Default,,0,0,0,,{\\i1}Second{\\i0}, with comma\\Nnext\n\
            Comment: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,no\n\
            Dialogue: 0,0:00:01.25,0:00:02.00,Default,,0,0,0,,First\n";
        assert_eq!(
            to_vtt(ass.as_bytes(), "ass").unwrap(),
            "WEBVTT\n\n00:00:01.250 --> 00:00:02.000\nFirst\n\n00:00:05.000 --> 00:00:06.500\n<i>Second</i>, with comma\nnext\n\n"
        );
    }

    #[test]
    fn vtt_passes_through() {
        let vtt = "WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n";
        assert_eq!(to_vtt(vtt.as_bytes(), "vtt").unwrap(), vtt);
        assert!(to_vtt(b"00:01.000 --> 00:02.000\nHi", "vtt").unwrap().starts_with("WEBVTT\n\n00:00:01.000"));
        assert_eq!(to_vtt(b"", "sub"), None);
    }

    #[test]
    fn knows_bitmap_codecs() {
        for (codec, text) in
            [("subrip", true), ("mov_text", true), ("hdmv_pgs_subtitle", false), ("dvd_subtitle", false)]
        {
            assert_eq!(is_text_codec(codec), text, "{codec}");
        }
    }
}

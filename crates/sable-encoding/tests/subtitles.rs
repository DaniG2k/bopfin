use std::time::Duration;

use encoding_rs::{Encoding, ISO_8859_7, WINDOWS_1252, WINDOWS_1253};
use sable_encoding::subtitles::{
    AssParser, Cue, SrtParser, SsaParser, SubtitleFormat, SubtitleParser, convert_to_webvtt, decode,
};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn cue(number: u32, start: u64, end: u64, text: &str) -> Cue {
    Cue {
        number,
        start: ms(start),
        end: ms(end),
        text: text.into(),
    }
}

fn srt_to_vtt(srt: &str) -> String {
    SrtParser.parse(srt).to_webvtt()
}

/// Text of a single ASS dialogue line after conversion.
fn ass_line(text: &str) -> String {
    let script =
        format!("[Events]\nFormat: Start, End, Text\nDialogue: 0:00:01.00,0:00:02.00,{text}\n");
    let vtt = AssParser.parse(&script).to_webvtt();
    let body = vtt.strip_prefix("WEBVTT\n\n").expect("header");
    body.split_once('\n')
        .map_or("", |(_, text)| text)
        .trim_end()
        .to_string()
}

// ------------------------------------------------------------------- SubRip

const HARBOUR: &str = "1
00:01:05,250 --> 00:01:08,900
The harbour lights are out,
so keep your voice down.

2
00:01:09,001 --> 00:01:10,750
Understood.
";

#[test]
fn srt_parses_numbers_times_and_multiline_text() {
    assert_eq!(
        SrtParser.parse(HARBOUR).cues,
        [
            cue(
                1,
                65_250,
                68_900,
                "The harbour lights are out,\nso keep your voice down."
            ),
            cue(2, 69_001, 70_750, "Understood."),
        ]
    );
}

#[test]
fn srt_keeps_blank_lines_inside_a_cue_and_original_numbering() {
    let srt = "87\n01:00:00,000 --> 01:00:02,500\nEl tren salió\n\nhace una hora,\n\n88\n01:00:02,600 --> 01:00:04,000\nasí que\n\ncaminaremos.\n";
    let track = SrtParser.parse(srt);
    assert_eq!(
        track.cues,
        [
            cue(87, 3_600_000, 3_602_500, "El tren salió\n\nhace una hora,"),
            cue(88, 3_602_600, 3_604_000, "así que\n\ncaminaremos."),
        ]
    );
    // A blank line would end a WebVTT cue early and lose the second half.
    assert!(
        track
            .to_webvtt()
            .contains("El tren salió\nhace una hora,\n\n")
    );
}

#[test]
fn srt_is_indifferent_to_bom_and_line_endings() {
    let expected = SrtParser.parse(HARBOUR);
    for variant in [
        format!("\u{feff}{HARBOUR}"),
        HARBOUR.replace('\n', "\r\n"),
        format!("\u{feff}{}", HARBOUR.replace('\n', "\r\n")),
        HARBOUR.replace('\n', "\r"),
        HARBOUR.trim_end().to_string(),
    ] {
        assert_eq!(SrtParser.parse(&variant), expected, "{variant:?}");
    }
}

#[test]
fn srt_tolerates_sloppy_timing_lines() {
    for (line, start, end) in [
        ("00:00:01.500 --> 00:00:02.500", 1_500, 2_500),
        ("0:0:1,5 --> 0:0:2,5", 1_500, 2_500),
        ("00:01,500-->00:02,500", 1_500, 2_500),
        (
            "00:00:01,500 --> 00:00:02,500  X1:100 X2:200 Y1:10 Y2:20",
            1_500,
            2_500,
        ),
        ("00:00:01 --> 00:00:02", 1_000, 2_000),
        ("100:00:00,000 --> 100:00:01,000", 360_000_000, 360_001_000),
    ] {
        let track = SrtParser.parse(&format!("1\n{line}\nhi\n"));
        assert_eq!(track.cues, [cue(1, start, end, "hi")], "{line}");
    }
}

#[test]
fn srt_numbers_cues_that_lack_a_counter() {
    let srt = "00:00:01,000 --> 00:00:02,000\none\n\n00:00:03,000 --> 00:00:04,000\ntwo\n";
    assert_eq!(
        SrtParser.parse(srt).cues,
        [cue(1, 1_000, 2_000, "one"), cue(2, 3_000, 4_000, "two")]
    );
}

#[test]
fn srt_keeps_numeric_dialogue() {
    let srt = "1\n00:00:01,000 --> 00:00:02,000\n42\n\n2\n00:00:03,000 --> 00:00:04,000\n7\n";
    assert_eq!(
        SrtParser.parse(srt).cues,
        [cue(1, 1_000, 2_000, "42"), cue(2, 3_000, 4_000, "7")]
    );
}

#[test]
fn srt_without_usable_cues_is_an_empty_track() {
    for input in [
        "",
        "\u{feff}",
        "not a subtitle",
        "1\n00:00:01,000 --> 00:00:02,000\n\n",
    ] {
        assert!(SrtParser.parse(input).cues.is_empty(), "{input:?}");
        assert_eq!(srt_to_vtt(input), "WEBVTT\n\n", "{input:?}");
    }
}

// --------------------------------------------------------------- SubStation

const ASS: &str = r"[Script Info]
; Written for this test
Title: Lighthouse
ScriptType: v4.00+

[V4+ Styles]
Format: Name, Fontname, Fontsize
Style: Default,Arial,40

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Comment: 0,0:00:00.00,0:00:09.00,Default,,0,0,0,,not shown
Dialogue: 0,0:00:03.25,0:00:07.40,Default,Keeper,0,0,0,,{\pos(320,60)}The lamp, once lit,\Nburns until morning
";

#[test]
fn ass_parses_dialogue_and_keeps_raw_overrides() {
    let track = AssParser.parse(ASS);
    assert_eq!(track.format, SubtitleFormat::Ass);
    assert_eq!(
        track.cues,
        [cue(
            1,
            3_250,
            7_400,
            "{\\pos(320,60)}The lamp, once lit,\nburns until morning"
        )]
    );
    assert_eq!(
        track.to_webvtt(),
        "WEBVTT\n\n00:00:03.250 --> 00:00:07.400\nThe lamp, once lit,\nburns until morning\n\n"
    );
}

#[test]
fn ssa_parses_marked_dialogue() {
    let ssa = "[Script Info]\r\nScriptType: v4.00\r\n\r\n[Events]\r\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\r\nDialogue: Marked=0,0:00:03.25,0:00:07.40,Plain,Keeper,0000,0000,0000,,{\\pos(320,60)}The lamp is lit\r\n";
    let track = SsaParser.parse(ssa);
    assert_eq!(track.format, SubtitleFormat::Ssa);
    assert_eq!(
        track.cues,
        [cue(1, 3_250, 7_400, "{\\pos(320,60)}The lamp is lit")]
    );
}

#[test]
fn ssa_follows_the_format_line_even_when_indented() {
    let ssa = "[Events]
        Format: Layer, Start, End, Text
        Dialogue: ,0:00:01.10,0:00:01.90,first
        Dialogue: ,0:00:02.10,0:00:02.90,second, with a comma
        Dialogue: ,0:00:03.10,0:00:03.90,third
        ";
    assert_eq!(
        SsaParser.parse(ssa).cues,
        [
            cue(1, 1_100, 1_900, "first"),
            cue(2, 2_100, 2_900, "second, with a comma"),
            cue(3, 3_100, 3_900, "third"),
        ]
    );
}

#[test]
fn ass_without_a_format_line_uses_the_standard_columns() {
    let ass = "\u{feff}[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,hello, there\n";
    assert_eq!(
        AssParser.parse(ass).cues,
        [cue(1, 1_000, 2_000, "hello, there")]
    );
}

#[test]
fn ass_ignores_other_sections_and_broken_lines() {
    let ass = "Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,outside\n[Events]\nDialogue: 0,oops,0:00:02.00,Default,,0,0,0,,bad time\nDialogue: 0,0:00:01.00\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,good\n[Fonts]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,font data\n";
    assert_eq!(AssParser.parse(ass).cues, [cue(1, 1_000, 2_000, "good")]);
}

#[test]
fn ass_overrides_become_webvtt_markup() {
    for (source, expected) in [
        (r"{\an8\fad(200,200)\c&H00FFFF&}Sign", "Sign"),
        (r"{\i1}Aside{\i0} spoken", "<i>Aside</i> spoken"),
        (r"{\b1}loud", "<b>loud</b>"),
        (r"{\b700}heavy{\b400} light", "<b>heavy</b> light"),
        (r"{\u1}under{\r}plain", "<u>under</u>plain"),
        // Overlapping styles still nest.
        (r"{\i1}a{\b1}b{\i0}c", "<i>a<b>b</b></i><b>c</b>"),
        (r"{\bord3\blur2\be1}edges", "edges"),
        (r"{\k20}ka{\k30}ra{\kf40}o", "karao"),
        (r"{\p1}m 0 0 l 100 0 100 100{\p0}after", "after"),
        (r"{a typesetter's note}text", "text"),
        (r"hard\hspace", "hard\u{a0}space"),
        (r"one\Ntwo\nthree", "one\ntwo\nthree"),
        (r"gap\N\Nclosed", "gap\nclosed"),
        (r"unclosed {brace", "unclosed {brace"),
        (r"{\p1}m 0 0 l 9 9", ""),
        (r"R&D <3 a --> b", "R&amp;D &lt;3 a --&gt; b"),
    ] {
        assert_eq!(ass_line(source), expected, "{source}");
    }
}

// ------------------------------------------------------------------- WebVTT

#[test]
fn webvtt_output_is_exact() {
    assert_eq!(
        srt_to_vtt(HARBOUR),
        "WEBVTT\n\n00:01:05.250 --> 00:01:08.900\nThe harbour lights are out,\nso keep your voice down.\n\n00:01:09.001 --> 00:01:10.750\nUnderstood.\n\n"
    );
}

#[test]
fn webvtt_keeps_overlapping_cues_separate_and_sorted() {
    let srt = "1\n00:00:05,000 --> 00:00:09,000\nlate\n\n2\n00:00:01,000 --> 00:00:06,000\nearly\n\n3\n00:00:01,000 --> 00:00:03,000\nshort\n";
    assert_eq!(
        srt_to_vtt(srt),
        "WEBVTT\n\n00:00:01.000 --> 00:00:06.000\nearly\n\n00:00:01.000 --> 00:00:03.000\nshort\n\n00:00:05.000 --> 00:00:09.000\nlate\n\n"
    );
}

#[test]
fn webvtt_drops_layered_duplicates_and_impossible_cues() {
    let ass = r"[Events]
Dialogue: 1,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\bord4}Glow
Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Glow
Dialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,Glow
Dialogue: 0,0:00:06.00,0:00:05.00,Default,,0,0,0,,backwards
Dialogue: 0,0:00:07.00,0:00:07.00,Default,,0,0,0,,instant
";
    assert_eq!(
        AssParser.parse(ass).to_webvtt(),
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nGlow\n\n00:00:03.000 --> 00:00:04.000\nGlow\n\n"
    );
}

#[test]
fn srt_markup_is_reduced_to_what_webvtt_allows() {
    for (source, expected) in [
        ("<i>thought</i>", "<i>thought</i>"),
        ("<I>shout</I>", "<i>shout</i>"),
        ("<font color=\"#ffff00\">yellow</font>", "yellow"),
        ("{\\an8}up top", "up top"),
        ("Tom & Jerry", "Tom &amp; Jerry"),
        ("already &amp; escaped", "already &amp; escaped"),
        ("1 < 2 > 0", "1 &lt; 2 &gt; 0"),
        ("<script>alert(1)</script>", "alert(1)"),
        ("a<br/>b", "a\nb"),
        ("{curly} stays", "{curly} stays"),
    ] {
        let vtt = srt_to_vtt(&format!("1\n00:00:01,000 --> 00:00:02,000\n{source}\n"));
        assert_eq!(
            vtt,
            format!("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n{expected}\n\n"),
            "{source}"
        );
    }
}

#[test]
fn webvtt_input_passes_through_cleaned_up() {
    let vtt = "\u{feff}WEBVTT\r\n\r\n00:01.000 --> 00:02.000 line:0\r\nhi\r\n";
    assert_eq!(
        convert_to_webvtt(vtt.as_bytes(), SubtitleFormat::Vtt),
        "WEBVTT\n\n00:01.000 --> 00:02.000 line:0\nhi\n"
    );
}

#[test]
fn formats_are_recognised_by_extension_and_codec_name() {
    for (name, expected) in [
        ("srt", Some(SubtitleFormat::Srt)),
        (".SRT", Some(SubtitleFormat::Srt)),
        ("subrip", Some(SubtitleFormat::Srt)),
        ("ass", Some(SubtitleFormat::Ass)),
        ("ssa", Some(SubtitleFormat::Ssa)),
        ("webvtt", Some(SubtitleFormat::Vtt)),
        ("PGSSUB", None),
    ] {
        assert_eq!(SubtitleFormat::from_name(name), expected, "{name}");
    }
}

// ---------------------------------------------------------------- encodings

const GREEK: &str = "Το πλοίο φεύγει αύριο το πρωί, μην αργήσεις.";

fn greek_srt() -> String {
    (1..=6)
        .map(|i| {
            format!(
                "{i}\n00:00:0{i},000 --> 00:00:0{i},900\n{GREEK}\nΗ θάλασσα είναι ήρεμη απόψε.\n\n"
            )
        })
        .collect()
}

fn encode(text: &str, encoding: &'static Encoding) -> Vec<u8> {
    let (bytes, _, lossy) = encoding.encode(text);
    assert!(!lossy, "{} cannot represent the sample", encoding.name());
    bytes.into_owned()
}

#[test]
fn legacy_code_pages_are_detected() {
    for encoding in [WINDOWS_1253, ISO_8859_7] {
        let vtt = convert_to_webvtt(&encode(&greek_srt(), encoding), SubtitleFormat::Srt);
        assert!(vtt.contains(GREEK), "{}", encoding.name());
        assert!(!vtt.contains(['\u{fffd}', '?']), "{}", encoding.name());
    }
    let french = "Où êtes-vous allé ? Le garçon a déjà mangé.";
    assert_eq!(decode(&encode(french, WINDOWS_1252)), french);
}

#[test]
fn byte_order_marks_select_the_encoding() {
    let text = greek_srt();
    let little: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let big: Vec<u8> = [0xfe, 0xff]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    let utf8: Vec<u8> = [0xef, 0xbb, 0xbf].into_iter().chain(text.bytes()).collect();
    for bytes in [little, big, utf8] {
        assert_eq!(decode(&bytes), text);
    }
}

#[test]
fn utf8_is_borrowed_not_copied() {
    assert!(matches!(
        decode(greek_srt().as_bytes()),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn conversion_is_stable_across_threads() {
    let source = |track: usize| -> String {
        (0..500)
            .map(|i| {
                let at = i * 4;
                let time =
                    |s: usize| format!("{:02}:{:02}:{:02},000", s / 3600, s / 60 % 60, s % 60);
                format!(
                    "{}\n{} --> {}\ntrack {track} cue {i}\n\n",
                    i + 1,
                    time(at),
                    time(at + 2)
                )
            })
            .collect()
    };
    let convert = |track| convert_to_webvtt(source(track).as_bytes(), SubtitleFormat::Srt);
    let baseline: Vec<String> = (0..8).map(convert).collect();
    for (track, vtt) in baseline.iter().enumerate() {
        assert_eq!(vtt.matches(" --> ").count(), 500);
        assert!(vtt.contains(&format!("track {track} cue 499\n")));
    }
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|track| scope.spawn(move || convert(track)))
            .collect();
        for (thread, expected) in threads.into_iter().zip(&baseline) {
            assert_eq!(&thread.join().expect("conversion thread"), expected);
        }
    });
}

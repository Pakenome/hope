use approx::assert_relative_eq;
use hope_ui::front::{fmt_mix, fmt_pan, fmt_stereo, fmt_volume, volume_db, MIX_DEFAULT, STEREO_DEFAULT, VOLUME_DEFAULT};
use hope_ui::{capture_from_normalized, capture_to_normalized, drag_to_value, knob_angle, CapturePill};

#[test]
fn knob_angle_limits() {
    assert_relative_eq!(knob_angle(0.0), -135f32.to_radians());
    assert_relative_eq!(knob_angle(1.0), 135f32.to_radians());
    assert_relative_eq!(knob_angle(0.5), 0.0);
    // Fora da faixa fica preso nos limites.
    assert_relative_eq!(knob_angle(-3.0), -135f32.to_radians());
    assert_relative_eq!(knob_angle(7.0), 135f32.to_radians());
}

#[test]
fn drag_full_travel_is_150px() {
    assert_eq!(drag_to_value(0.0, -150.0), 1.0);
    assert_eq!(drag_to_value(0.5, 1000.0), 0.0);
    assert_relative_eq!(drag_to_value(0.5, -75.0), 1.0);
    assert_relative_eq!(drag_to_value(0.2, 15.0), 0.1, epsilon = 1e-6);
    assert_eq!(drag_to_value(0.3, f32::NAN), 0.3);
}

#[test]
fn capture_pill_cycles_free_recording_frozen() {
    let s = CapturePill::Free;
    assert_eq!(s.next(), CapturePill::Recording);
    assert_eq!(s.next().next(), CapturePill::Frozen);
    assert_eq!(s.next().next().next(), CapturePill::Free);
    assert_eq!(CapturePill::Recording.label(), "GRAVANDO…");
    for c in [CapturePill::Free, CapturePill::Recording, CapturePill::Frozen] {
        assert_eq!(capture_from_normalized(capture_to_normalized(c)), c);
    }
}

#[test]
fn front_knob_formats_match_prototype() {
    assert_eq!(fmt_mix(MIX_DEFAULT), "72% efeito");
    assert_eq!(fmt_volume(VOLUME_DEFAULT), "0.0 dB");
    assert_eq!(fmt_volume(1.0), "+12.0 dB");
    assert_eq!(fmt_volume(0.0), "-24.0 dB");
    assert_relative_eq!(volume_db(VOLUME_DEFAULT), 0.0, epsilon = 1e-5);
    assert_eq!(fmt_pan(0.5), "centro");
    assert_eq!(fmt_pan(0.25), "E 50");
    assert_eq!(fmt_pan(1.0), "D 100");
    assert_eq!(fmt_stereo(STEREO_DEFAULT), "120%");
}

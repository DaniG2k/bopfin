import { useCallback, useEffect, useState, type RefObject } from "react";

/**
 * Safari's AirPlay API for media elements, which TypeScript's DOM library doesn't cover:
 * https://developer.apple.com/documentation/webkitjs/adding_an_airplay_button_to_your_safari_media_controls
 */

interface WebKitPlaybackTargetAvailabilityEvent extends Event {
  readonly availability: "available" | "not-available";
}

interface AirPlayVideoElement extends HTMLVideoElement {
  readonly webkitCurrentPlaybackTargetIsWireless: boolean;
  webkitShowPlaybackTargetPicker(): void;
}

declare global {
  interface HTMLVideoElementEventMap {
    webkitplaybacktargetavailabilitychanged: WebKitPlaybackTargetAvailabilityEvent;
    webkitcurrentplaybacktargetiswirelesschanged: Event;
  }
}

/** True in Safari and other WebKit browsers on Apple devices. */
export function supportsAirPlay(video: HTMLVideoElement): video is AirPlayVideoElement {
  const { webkitShowPlaybackTargetPicker } = video as Partial<AirPlayVideoElement>;
  return "WebKitPlaybackTargetAvailabilityEvent" in window && typeof webkitShowPlaybackTargetPicker === "function";
}

export function isAirPlaying(video: HTMLVideoElement): boolean {
  return supportsAirPlay(video) && Boolean(video.webkitCurrentPlaybackTargetIsWireless);
}

interface AirPlay {
  /** There is a device nearby to play on. */
  available: boolean;
  /** The video is playing on another device right now. */
  active: boolean;
  /** Opens the system's device picker. Has to be called from a user gesture. */
  showPicker: () => void;
}

export function useAirPlay(videoRef: RefObject<HTMLVideoElement | null>): AirPlay {
  const [available, setAvailable] = useState(false);
  const [active, setActive] = useState(false);

  useEffect(() => {
    const video = videoRef.current;
    if (!video || !supportsAirPlay(video)) return;
    const onAvailability = (event: WebKitPlaybackTargetAvailabilityEvent) => setAvailable(event.availability === "available");
    const onTarget = () => setActive(isAirPlaying(video));
    onTarget();
    // WebKit reports the current availability as soon as somebody listens.
    video.addEventListener("webkitplaybacktargetavailabilitychanged", onAvailability);
    video.addEventListener("webkitcurrentplaybacktargetiswirelesschanged", onTarget);
    return () => {
      video.removeEventListener("webkitplaybacktargetavailabilitychanged", onAvailability);
      video.removeEventListener("webkitcurrentplaybacktargetiswirelesschanged", onTarget);
    };
  }, [videoRef]);

  const showPicker = useCallback(() => {
    const video = videoRef.current;
    if (video && supportsAirPlay(video)) video.webkitShowPlaybackTargetPicker();
  }, [videoRef]);

  return { available, active, showPicker };
}

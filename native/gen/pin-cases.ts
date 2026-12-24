// The geometry of pinned screenshots (src/main/studio/pinMath.ts), for the Rust port: inputs and what the app gives.
import {
  cascadedBounds,
  clampBoundsToDisplays,
  clampPinScale,
  initialPinScale,
  movedBounds,
  pinWindowSize,
  zoomedBounds,
} from '../../src/main/studio/pinMath';
import type { DisplayLike } from '../../src/main/windows/placement';

const PRIMARY: DisplayLike = {
  id: 1,
  bounds: { x: 0, y: 0, width: 1920, height: 1080 },
  workArea: { x: 0, y: 0, width: 1920, height: 1040 },
  scaleFactor: 1,
};
const SECOND: DisplayLike = {
  id: 2,
  bounds: { x: 1920, y: 0, width: 1280, height: 720 },
  workArea: { x: 1920, y: 0, width: 1280, height: 680 },
  scaleFactor: 1.5,
};
const DISPLAYS = [PRIMARY, SECOND];

const IMAGES = [
  { width: 1920, height: 1080 },
  { width: 100, height: 100 },
  { width: 20, height: 20 },
  { width: 4000, height: 2000 },
  { width: 1, height: 1 },
  { width: 333, height: 3000 },
];
const SCALES = [0.01, 0.1, 0.33, 0.5, 1, 1.25, 8, 100];
const FACTORS = [1, 1.25, 1.5, 2, 0];
const WINDOWS = [
  { x: 100, y: 100, width: 400, height: 300 },
  { x: -5000, y: -5000, width: 400, height: 300 },
  { x: 3190, y: 700, width: 200, height: 100 },
  { x: 1919, y: 1079, width: 20, height: 20 },
  { x: 10.5, y: -0.5, width: 33, height: 17 },
];

export function pinCases() {
  return {
    sizes: IMAGES.flatMap((image) =>
      SCALES.flatMap((scale) =>
        FACTORS.map((factor) => {
          const clamped = clampPinScale(scale, image, factor);
          return {
            image,
            scale,
            factor,
            clamped,
            size: pinWindowSize(image, clamped, factor),
          };
        }),
      ),
    ),
    initial: IMAGES.flatMap((image) =>
      DISPLAYS.map((display, at) => ({ image, at, scale: initialPinScale(image, display) })),
    ),
    zoomed: WINDOWS.flatMap((current) =>
      [undefined, { x: 0, y: 0 }, { x: 37, y: 61 }, { x: 9999, y: -1 }].map((anchor) => ({
        current,
        anchor: anchor ?? null,
        next: { width: 533, height: 211 },
        bounds: zoomedBounds(current, { width: 533, height: 211 }, anchor),
      })),
    ),
    kept: WINDOWS.map((window) => ({
      window,
      bounds: clampBoundsToDisplays(window, DISPLAYS),
    })),
    moved: WINDOWS.flatMap((current) =>
      [
        { x: 50, y: 60 },
        { x: 2500.4, y: 10.6 },
        { x: -900, y: 2000 },
      ].map((target) => ({
        current,
        target,
        image: IMAGES[0],
        scale: 0.5,
        bounds: movedBounds(current, target, IMAGES[0]!, 0.5, DISPLAYS),
      })),
    ),
    cascaded: [
      { width: 400, height: 300 },
      { width: 3000, height: 2000 },
    ].flatMap((size) =>
      [0, 1, 7, 8, 11].flatMap((index) =>
        DISPLAYS.map((display, at) => ({
          size,
          index,
          at,
          bounds: cascadedBounds(size, display, index),
        })),
      ),
    ),
    displays: DISPLAYS,
  };
}

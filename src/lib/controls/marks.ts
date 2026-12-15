// The waveforms around the rotary selectors of WAVE and SHAPE, in the order
// of the parameter tables. Drawn for this editor in a 20 x 12 box; where the
// panel prints words, the editor does too.

export type Mark = { path: string } | { words: string[] } | { boxed: string };

/** OSC waveforms: SAW, SQU, PW-SQU, TRI, SINE, NOISE, FB-OSC, SUPER-SAW, EXT-IN. */
export const WAVE_MARKS: Mark[] = [
  { path: "M1 11 L9 1 V11 L17 1 V11" },
  { path: "M1 11 V1 H6 V11 H11 V1 H16 V11 H19" },
  { path: "M1 11 V1 H3.5 V11 H10 V1 H12.5 V11 H19" },
  { path: "M1 11 L5.5 1 L10 11 L14.5 1 L19 11" },
  { path: "M1 6 Q5.5 -4 10 6 T19 6" },
  { words: ["NOISE"] },
  { words: ["FB OSC"] },
  { words: ["SUPER", "SAW"] },
  { boxed: "EXT IN" },
];

/** LFO shapes: TRI, SIN, SAW, SQR, TRP, S&H, RND. */
export const SHAPE_MARKS: Mark[] = [
  { path: "M1 11 L5.5 1 L10 11 L14.5 1 L19 11" },
  { path: "M1 6 Q5.5 -4 10 6 T19 6" },
  { path: "M1 11 L10 1 V11 L19 1 V11" },
  { path: "M1 11 V1 H10 V11 H19 V1" },
  { path: "M1 11 L4 1 H8 L11 11 H14 L17 1 H19" },
  { path: "M1 8 H4 V3 H7 V10 H10 V5 H13 V1 H16 V7 H19" },
  { words: ["RANDOM"] },
];

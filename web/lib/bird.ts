// Vector Tessryn bird, traced from assets/tessryn-bird.png. viewBox 0 0 770 480.
// The wing pivots at the shoulder, WING_ORIGIN, in the same coordinates.
export const BIRD = {
  wing: "30,30 425,92 550,198 264,334 314,252 238,244 135,175 360,187 426,258 434,252 372,168 155,135",
  belly: "272,338 558,216 502,322 432,358",
  body: "M42,440 L298,252 L260,342 L432,370 L506,328 L568,212 L492,110 C560,78 640,62 700,95 C725,110 740,138 744,160 L754,178 C758,192 754,202 749,197 C743,185 732,177 715,173 L695,171 C662,173 642,196 622,232 L582,300 C556,342 506,372 440,384 L410,386 Z",
  legs: "343,377 392,380 382,410 420,446 472,446 520,470 318,470 350,450 372,438 322,404",
  eye: "M600,118 L688,122 C684,136 671,146 652,146 C633,146 615,133 600,118 Z",
} as const;

export const WING_ORIGIN = "520 200";

export interface BirdPalette {
  wing: string;
  belly: string;
  body: string;
  eye: string;
  pupil: string;
}

export type PaletteName = "ink" | "paper";

export const PALETTES: Record<PaletteName, BirdPalette> = {
  ink: { wing: "#C0592C", belly: "#F0B987", body: "#2B7C86", eye: "#F4EEE3", pupil: "#071315" },
  paper: { wing: "#A9502B", belly: "#F0B987", body: "#0D3B4A", eye: "#FFFFFF", pupil: "#0D3B4A" },
};

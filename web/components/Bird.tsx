import type { CSSProperties } from "react";
import { BIRD, PALETTES, type PaletteName } from "../lib/bird";

export interface BirdPartsProps {
  palette?: PaletteName;
  /** Class prefix: parts get `${prefix}-wing`, `${prefix}-body` and so on, for GSAP to target. */
  prefix?: string;
  legs?: boolean;
  eye?: boolean;
  pupil?: boolean;
  outline?: string;
}

/**
 * The Tessryn bird's parts as SVG elements, for use inside an <svg viewBox="0 0 770 480">
 * or a transformed <g>. Each part carries a class so GSAP can animate it.
 */
export function BirdParts({ palette = "ink", prefix = "bird", legs = true, eye = true, pupil = false, outline }: BirdPartsProps) {
  const c = PALETTES[palette];
  return (
    <>
      <polygon className={`${prefix}-wing`} fill={c.wing} points={BIRD.wing} />
      <polygon className={`${prefix}-belly`} fill={c.belly} points={BIRD.belly} />
      <path className={`${prefix}-body`} fill={c.body} d={BIRD.body} stroke={outline} strokeWidth={outline ? 14 : undefined} />
      {legs && <polygon className={`${prefix}-legs`} fill={c.body} points={BIRD.legs} />}
      {eye && <path className={`${prefix}-eye`} fill={c.eye} d={BIRD.eye} />}
      {pupil && <circle className={`${prefix}-pupil`} fill={c.pupil} cx="654" cy="132" r="9" />}
    </>
  );
}

export interface BirdProps extends BirdPartsProps {
  width?: number;
  /** Accessible name. Without one the bird is decorative and hidden from assistive tech. */
  label?: string;
  className?: string;
  style?: CSSProperties;
}

/** A standalone bird. Decorative unless a label is given. */
export default function Bird({ width = 44, label, className, style, ...parts }: BirdProps) {
  const height = Math.round((width * 480) / 770);
  return (
    <svg
      viewBox="0 0 770 480"
      width={width}
      height={height}
      className={className}
      style={style}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      <BirdParts {...parts} />
    </svg>
  );
}

export interface BirdGroupProps extends BirdPartsProps {
  scale?: number;
  className?: string;
  transform?: string;
}

/** The bird centred on the origin and scaled, for placing inside a larger SVG. */
export function BirdGroup({ scale = 0.1, className, transform, ...parts }: BirdGroupProps) {
  return (
    <g className={className} transform={transform}>
      <g transform={`scale(${scale}) translate(-392 -250)`}>
        <BirdParts {...parts} />
      </g>
    </g>
  );
}

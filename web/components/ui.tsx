import Link from "next/link";
import type { ComponentProps, ReactNode } from "react";

/** Joins class names, skipping falsy ones. */
export function cx(...classes: Array<string | false | null | undefined>): string {
  return classes.filter(Boolean).join(" ");
}

type Div = ComponentProps<"div">;
type P = ComponentProps<"p">;

export function Wrap({ className, ...rest }: Div) {
  return <div className={cx("mx-auto w-full max-w-[1280px] px-5 sm:px-8", className)} {...rest} />;
}

export function Section({ className, ...rest }: ComponentProps<"section">) {
  return <section className={cx("py-20 nav:py-28", className)} {...rest} />;
}

export function Eyebrow({ className, ...rest }: P) {
  return <p className={cx("font-mono text-xs uppercase tracking-[0.1em] text-peach paper:text-rust-deep", className)} {...rest} />;
}

export function Display({ className, ...rest }: ComponentProps<"h1">) {
  return <h1 className={cx("text-[clamp(48px,6.6vw,100px)] font-semibold leading-[0.97] tracking-[-0.055em]", className)} {...rest} />;
}

export function H2({ className, ...rest }: ComponentProps<"h2">) {
  return <h2 className={cx("mt-3.5 text-[clamp(38px,4.8vw,66px)] font-semibold leading-[1.03] tracking-[-0.045em]", className)} {...rest} />;
}

/** The serif italic accent used in headings. */
export function Accent({ className, ...rest }: ComponentProps<"em">) {
  return <em className={cx("font-serif font-normal italic tracking-[-0.02em] text-peach paper:text-rust-paper", className)} {...rest} />;
}

export function Lead({ className, ...rest }: P) {
  return <p className={cx("max-w-[620px] text-[clamp(17px,1.4vw,19px)] leading-[1.55] text-muted paper:text-paper-text", className)} {...rest} />;
}

export function Body({ className, ...rest }: P) {
  return <p className={cx("text-base leading-[1.55] text-muted", className)} {...rest} />;
}

export function Fineprint({ className, ...rest }: P) {
  return <p className={cx("mt-4 font-mono text-xs text-muted-3 paper:text-paper-muted", className)} {...rest} />;
}

const BUTTON = {
  peach: "bg-peach text-ink hover:bg-peach-hi hover:text-ink",
  ghost: "border-line-2 text-paper hover:border-peach hover:text-paper",
};

type ButtonProps = { href: string; variant?: keyof typeof BUTTON; size?: "lg" | "sm"; className?: string; children: ReactNode };

/** A link styled as a pill button. External links render a plain <a>. */
export function Button({ href, variant = "peach", size = "lg", className, children }: ButtonProps) {
  const cls = cx(
    "inline-flex items-center gap-2.5 rounded-full border border-transparent no-underline",
    size === "lg" ? "min-h-13 px-6 text-base font-semibold" : "min-h-11 px-4.5 text-[15px] font-medium",
    variant === "peach" && size === "sm" && "font-semibold",
    BUTTON[variant],
    className,
  );
  return href.startsWith("http") ? <a href={href} className={cls}>{children}</a> : <Link href={href} className={cls}>{children}</Link>;
}

export function Chip({ className, ...rest }: ComponentProps<"span">) {
  return <span className={cx("inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border border-line-3 bg-panel px-3 py-1.5 font-mono text-xs text-text-2", className)} {...rest} />;
}

/** A pressable pill; style follows aria-pressed. */
export function Toggle({ className, ...rest }: ComponentProps<"button">) {
  return (
    <button
      type="button"
      className={cx(
        "inline-flex min-h-11 items-center gap-2.5 rounded-full border border-line-3 bg-transparent px-4 text-sm font-medium text-muted-2 hover:text-paper",
        "aria-pressed:border-peach aria-pressed:bg-peach aria-pressed:text-ink",
        "paper:border-teal paper:text-[15px] paper:text-teal paper:aria-pressed:bg-teal paper:aria-pressed:text-paper",
        className,
      )}
      {...rest}
    />
  );
}

export function Toggles({ className, ...rest }: Div) {
  return <div className={cx("flex flex-wrap gap-2", className)} {...rest} />;
}

export function Card({ className, ...rest }: ComponentProps<"article">) {
  return <article className={cx("rounded-[20px] border border-line bg-panel p-7", className)} {...rest} />;
}

export function CardTitle({ className, ...rest }: ComponentProps<"h3">) {
  return <h3 className={cx("text-[23px] font-semibold leading-[1.15] tracking-[-0.03em]", className)} {...rest} />;
}

const STATUS: Record<string, string> = {
  pass: "border-0 bg-peach text-ink",
  fail: "border-0 bg-rust text-paper",
  blocked: "border-0 bg-line-3 text-paper",
  "in-progress": "border-solid border-peach text-peach",
  done: "border-0 bg-teal-lift text-paper",
};

/** Status pill for gates, releases and work packages. Unknown or not-run statuses are dashed. */
export function StatusBadge({ status, className }: { status: string; className?: string }) {
  return (
    <span className={cx("whitespace-nowrap rounded-full border border-dashed border-muted-3 px-2.5 py-0.5 font-mono text-xs text-muted-2 paper:border-[#a99f8e] paper:text-paper-muted", STATUS[status], className)}>
      {status}
    </span>
  );
}

export function Grid({ min = 260, className, style, ...rest }: Div & { min?: number }) {
  return <div className={cx("grid gap-4", className)} style={{ gridTemplateColumns: `repeat(auto-fit, minmax(${min}px, 1fr))`, ...style }} {...rest} />;
}

export function Arrow({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d="M5 12h14M13 6l6 6-6 6" />
    </svg>
  );
}

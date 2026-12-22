import type {
  ButtonHTMLAttributes,
  HTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
  SelectHTMLAttributes,
  TextareaHTMLAttributes,
} from "react";
import { SearchIcon } from "../../icons";

function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

export interface InputProps extends InputHTMLAttributes<HTMLInputElement> {}

export function Input({ className, ...props }: InputProps) {
  return <input className={cx("lf-input", className)} {...props} />;
}

export interface SearchInputProps extends InputHTMLAttributes<HTMLInputElement> {
  containerClassName?: string;
}

export function SearchInput({
  className,
  containerClassName,
  style,
  ...props
}: SearchInputProps) {
  return (
    <div
      className={cx(containerClassName)}
      style={{
        position: "relative",
        display: "inline-flex",
        alignItems: "center",
        width: "100%",
      }}
    >
      <span
        aria-hidden="true"
        style={{
          position: "absolute",
          left: 10,
          display: "inline-flex",
          color: "#64748b",
          pointerEvents: "none",
        }}
      >
        <SearchIcon />
      </span>
      <input
        type="search"
        className={cx("lf-input", className)}
        style={{ paddingLeft: 32, width: "100%", ...style }}
        {...props}
      />
    </div>
  );
}

export interface TextareaProps extends TextareaHTMLAttributes<HTMLTextAreaElement> {}

export function Textarea({ className, ...props }: TextareaProps) {
  return <textarea className={cx("lf-textarea", className)} {...props} />;
}

export interface SelectProps extends SelectHTMLAttributes<HTMLSelectElement> {}

export function Select({ className, ...props }: SelectProps) {
  return <select className={cx("lf-select", className)} {...props} />;
}

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

export function Button({
  variant = "secondary",
  size = "md",
  type = "button",
  className,
  ...props
}: ButtonProps) {
  const variantClass =
    variant === "primary"
      ? "lf-btn-primary"
      : variant === "danger"
        ? "lf-btn-danger"
        : variant === "ghost"
          ? "lf-btn-ghost"
          : "lf-btn-secondary";
  return (
    <button
      type={type}
      className={cx("lf-btn", `lf-btn-${size}`, variantClass, className)}
      {...props}
    />
  );
}

export interface CardProps extends HTMLAttributes<HTMLDivElement> {}

export function Card({ className, ...props }: CardProps) {
  return <div className={cx("lf-section-card", className)} {...props} />;
}

export interface PageMainProps extends HTMLAttributes<HTMLElement> {}

/**
 * Canonical top-level content container matching the top bar's 1320px / 24px horizontal
 * grid and enforcing consistent vertical breathing room below the sticky masthead.
 */
export function PageMain({ className, ...props }: PageMainProps) {
  return <main className={cx("lf-site-main", className)} {...props} />;
}

export function Badge({
  tone = "default",
  className,
  children,
}: {
  tone?: "default" | "gold";
  className?: string;
  children: ReactNode;
}) {
  return (
    <span className={cx("lf-badge", tone === "gold" && "lf-badge-gold", className)}>
      {children}
    </span>
  );
}

export function EmptyState({
  children,
  className,
}: {
  children: ReactNode;
  className?: string;
}) {
  return <div className={cx("lf-empty-state", className)}>{children}</div>;
}

export function Skeleton({
  width = "100%",
  height = 20,
  className,
}: {
  width?: number | string;
  height?: number | string;
  className?: string;
}) {
  return (
    <div
      aria-hidden="true"
      className={cx("lf-skeleton", className)}
      style={{ width, height }}
    />
  );
}

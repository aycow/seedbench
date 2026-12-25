import React, { useEffect, useRef, useState } from "react";
import { X, type LucideIcon } from "lucide-react";
import { clamp, radialCenter, sector } from "./model";
import { S, emit } from "./store";
export type Action = [string, LucideIcon, () => unknown, string?];
let popup: {
  x: number;
  y: number;
  actions: Action[];
  list: boolean;
  mark: boolean;
} | null = null;
export function dismiss() {
  popup = null;
  emit();
}
export function menu(
  x: number,
  y: number,
  actions: Action[],
  list = false,
  mark = false,
) {
  popup = { x, y, actions, list, mark };
  emit();
}
export function popupOpen() {
  return !!popup;
}
export function MenuHost() {
  return popup ? (
    <Menu key={popup.x + ":" + popup.y + popup.list} {...popup} />
  ) : null;
}
function Menu({ x, y, actions, list, mark }: NonNullable<typeof popup>) {
  const box = useRef<HTMLDivElement>(null);
  const [idx, hover] = useState(-1);
  const n = actions.length;
  const p = radialCenter(x, y, innerWidth, innerHeight);
  function pick(i: number) {
    dismiss();
    if (i >= 0) actions[i][2]();
  }
  useEffect(() => {
    const prev = document.activeElement as HTMLElement;
    box.current?.focus();
    const keys = (e: KeyboardEvent) => {
      if (e.key === "Escape") dismiss();
      else if (e.key === "Enter" && e.target === box.current) pick(idx);
      else if (e.key.startsWith("Arrow"))
        hover(
          (i) =>
            (i + n + (["ArrowRight", "ArrowDown"].includes(e.key) ? 1 : -1)) %
            n,
        );
      else if (+e.key >= 1 && +e.key <= n) pick(+e.key - 1);
      else return;
      e.stopPropagation();
      e.preventDefault();
    };
    function up(e: PointerEvent) {
      if (mark && Math.hypot(e.clientX - x, e.clientY - y) > 24)
        pick(sector(e.clientX - p.x, e.clientY - p.y, n));
    }
    window.addEventListener("keydown", keys, true);
    window.addEventListener("pointerup", up);
    return () => {
      window.removeEventListener("keydown", keys, true);
      window.removeEventListener("pointerup", up);
      prev?.focus?.({ preventScroll: true });
    };
  }, [idx]);
  const xy = (a: number, r: number) => [
    145 + Math.sin(a) * r,
    145 - Math.cos(a) * r,
  ];
  const step = (Math.PI * 2) / n;
  return (
    <div
      className="scrim"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) dismiss();
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {list ? (
        <div
          ref={box}
          className="menu stack"
          role="menu"
          tabIndex={-1}
          style={{
            left: clamp(x, 6, innerWidth - 258),
            top: clamp(y, 6, innerHeight - (n * 35 + 22)),
            width: 250,
          }}
        >
          {actions.map(([label, I, , key], i) => (
            <button
              role="menuitem"
              key={i}
              className={idx === i ? "active" : ""}
              onClick={() => pick(i)}
            >
              <I />
              {label}
              {key && <kbd>{key}</kbd>}
            </button>
          ))}
        </div>
      ) : (
        <div
          className="radial"
          ref={box}
          tabIndex={-1}
          role="menu"
          aria-label="Quick actions"
          style={{ left: p.x - 145, top: p.y - 145 }}
          onPointerMove={(e) =>
            hover(sector(e.clientX - p.x, e.clientY - p.y, n))
          }
          onPointerLeave={() => hover(-1)}
          onClick={() => pick(idx)}
        >
          <svg width="290" height="290">
            <circle cx="145" cy="145" r="144" fill="#101315" />
            {actions.map(([label], i) => {
              const a = (i - 0.5) * step,
                b = a + step;
              return (
                <path
                  key={label}
                  d={
                    "M" +
                    xy(a, 43) +
                    " L" +
                    xy(a, 143) +
                    " A143 143 0 0 1 " +
                    xy(b, 143) +
                    " L" +
                    xy(b, 43) +
                    " A43 43 0 0 0 " +
                    xy(a, 43) +
                    "Z"
                  }
                  stroke="#111518"
                  strokeWidth="2"
                  fill={idx === i ? "#246b66" : "#242a30"}
                />
              );
            })}
          </svg>
          {actions.map(([label, I], i) => {
            const [left, top] = xy(step * i, 96);
            return (
              <button
                key={i}
                role="menuitem"
                style={{ left, top }}
                className={idx === i ? "hot" : ""}
                onClick={(e) => {
                  e.stopPropagation();
                  pick(i);
                }}
              >
                <I />
                {label}
              </button>
            );
          })}
          <button
            style={{ left: 145, top: 145 }}
            title="Cancel"
            onClick={(e) => {
              e.stopPropagation();
              dismiss();
            }}
          >
            <X />
            Cancel
          </button>
        </div>
      )}
    </div>
  );
}
export function Dialog({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const close = () => {
    S.modal = "";
    emit();
  };
  useEffect(() => {
    const el = ref.current;
    const item = el?.querySelector<HTMLElement>(
      "input:not([type=checkbox]),button:last-child",
    );
    item?.focus();
    return () => {};
  }, [title]);
  return (
    <div
      className="overlay"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal
        aria-label={title}
        className="modal stack"
        onKeyDown={(e) => {
          if (e.key === "Tab") {
            const a = Array.from(
              ref.current!.querySelectorAll<HTMLElement>(
                "button:not(:disabled),input,select",
              ),
            );
            if (
              (e.shiftKey && e.target === a[0]) ||
              (!e.shiftKey && e.target === a.at(-1))
            ) {
              e.preventDefault();
              (e.shiftKey ? a.at(-1) : a[0])?.focus();
            }
          }
        }}
      >
        <div className="between">
          <h2>{title}</h2>
          <button title="Close" className="icon" onClick={close}>
            <X />
          </button>
        </div>
        {children}
      </div>
    </div>
  );
}

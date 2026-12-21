export function Toggle({
  pressed,
  onPressedChange,
  id,
}: {
  pressed: boolean;
  onPressedChange: (v: boolean) => void;
  id?: string;
}) {
  return (
    <button
      aria-pressed={pressed}
      onClick={() => onPressedChange(!pressed)}
      className={`w-14 h-6 border relative flex items-center px-1 transition-colors ${
        pressed
          ? "border-foreground bg-foreground/20"
          : "border-border bg-background"
      }`}
      {...(id ? { "aria-labelledby": id } : {})}
    >
      <div
        className={`w-4 h-4 absolute transition-all ${
          pressed ? "bg-foreground right-1" : "bg-border left-1"
        }`}
      />
    </button>
  );
}

export function MiniToggle({
  pressed,
  onPressedChange,
  id,
}: {
  pressed: boolean;
  onPressedChange: (v: boolean) => void;
  id?: string;
}) {
  return (
    <button
      aria-pressed={pressed}
      onClick={() => onPressedChange(!pressed)}
      className={`w-10 h-5 border relative flex items-center px-1 transition-colors ${
        pressed
          ? "border-foreground bg-foreground/20"
          : "border-border bg-background"
      }`}
      {...(id ? { "aria-labelledby": id } : {})}
    >
      <div
        className={`w-3 h-3 absolute transition-all ${
          pressed ? "bg-foreground right-1" : "bg-border left-1"
        }`}
      />
    </button>
  );
}

export function BrutalSlider({
  value,
  onChange,
  min,
  max,
  label,
  id,
}: {
  value: number;
  onChange: (v: number) => void;
  min: number;
  max: number;
  label: string;
  id: string;
}) {
  return (
    <div>
      <div className="flex justify-between mb-2">
        <label
          className="font-label text-xs uppercase tracking-widest text-muted-foreground"
          htmlFor={id}
        >
          {label}
        </label>
        <span className="font-label text-xs text-foreground">
          {value} MIN
        </span>
      </div>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(e) => onChange(parseInt(e.target.value))}
        className="w-full"
      />
    </div>
  );
}

interface PicksProps<T extends string> {
  label: string;
  value: T;
  /** `end`는 그것을 골랐을 때의 결과 */
  options: { value: T; label: string; end?: string }[];
  onChange: (value: T) => void;
}

/** 하나만 고르는 목록. 한 줄에 하나씩 놓고, 골랐을 때의 결과가 있으면 오른쪽에 적는다. */
export function Picks<T extends string>({ label, value, options, onChange }: PicksProps<T>) {
  return (
    <div role="radiogroup" aria-label={label} className="tidy-picks">
      {options.map(({ value: option, label: name, end }) => (
        <button key={option} type="button" role="radio" aria-checked={option === value} onClick={() => option !== value && onChange(option)}>
          {name}{end && <small className="cut" data-tip={end}>{end}</small>}
        </button>
      ))}
    </div>
  );
}

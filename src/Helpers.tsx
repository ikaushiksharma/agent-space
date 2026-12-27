import type { Helper } from "./engine";

const SHOWN = 3;

/** What the helpers of an agent are doing, one line each. */
export function Helpers({ helpers }: { helpers: Helper[] }) {
  const more = helpers.length - SHOWN;
  return (
    <>
      {helpers.slice(0, SHOWN).map(({ name, step }, index) => (
        <p key={index} title={step ? `${name}: ${step}` : name}>
          Helper: <strong>{name}</strong>
          {step && `, ${step}`}
        </p>
      ))}
      {more > 0 && <p>and {more} more helping</p>}
    </>
  );
}

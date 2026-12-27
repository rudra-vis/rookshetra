import { Link } from 'react-router';

export interface Crumb {
  label: string;
  /** Where the part leads; the last part is the screen itself and has none. */
  to?: string;
  /** Called instead of leaving when the part leads to the screen the person is already on. */
  onSelect?: () => void;
}

/** "Games › ann_plays vs rival2 › move 26": every part but the last is a link (Step 10aa). */
export function Breadcrumb({ items }: { items: Crumb[] }) {
  return (
    <nav className="breadcrumb" aria-label="Breadcrumb">
      <ol>
        {items.map((item, i) => (
          <li key={`${String(i)}-${item.label}`} aria-current={i === items.length - 1 ? 'page' : undefined}>
            {item.to !== undefined && i < items.length - 1 ? <Link
                to={item.to}
                onClick={(e) => {
                  if (item.onSelect) {
                    e.preventDefault();
                    item.onSelect();
                  }
                }}
              >
                {item.label}
              </Link> : <span>{item.label}</span>}
          </li>
        ))}
      </ol>
    </nav>
  );
}

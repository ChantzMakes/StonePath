// One gallery section: title, a line of README, then the demo.

import type { ReactNode } from "react";

export function Section({ title, readme, children }: { title: string; readme: string; children: ReactNode }) {
  return (
    <section className="gl-section">
      <h2 className="gl-title">{title}</h2>
      <p className="sp-note">{readme}</p>
      <div className="gl-demo">{children}</div>
    </section>
  );
}

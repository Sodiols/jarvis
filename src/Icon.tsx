const PATHS: Record<string, string> = {
  Talk: "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM6 11a6 6 0 0 0 12 0M12 17v4",
  Home: "M4 11l8-7 8 7M6 9.5V20h12V9.5",
  History: "M4 5h16v11H10l-5 4v-4H4Z",
  Day: "M4 6h16v14H4ZM4 10h16M8 3v4M16 3v4",
  Memory: "M6 4h12v16l-6-4-6 4Z",
  Knowledge: "M4 6h6l2 2h8v11H4Z",
  Settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
};

export function Icon({ name }: { name: string }) {
  return <svg viewBox="0 0 24 24" className="size-5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={PATHS[name]} /></svg>;
}

export async function getCurrent(): Promise<string[] | null> {
  return null;
}

export async function onOpenUrl(
  _handler: (urls: string[]) => void,
): Promise<() => void> {
  return () => {};
}

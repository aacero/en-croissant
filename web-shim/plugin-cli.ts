export async function getMatches(): Promise<{
  args: Record<string, { value: unknown; occurrences: number }>;
  subcommand: null;
}> {
  return {
    args: {
      file: { value: null, occurrences: 0 },
    },
    subcommand: null,
  };
}

import {
  ActionIcon,
  Badge,
  Button,
  Divider,
  Group,
  Popover,
  SegmentedControl,
  Stack,
  Text,
  Tooltip,
  UnstyledButton,
} from "@mantine/core";
import {
  IconCheck,
  IconLayoutBoardSplit,
  IconLayoutColumns,
  IconLayoutGrid,
  IconLayoutRows,
  IconRotate,
} from "@tabler/icons-react";
import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { useState } from "react";
import {
  boardLayoutPresetAtom,
  compactWindowsStateAtom,
  resolvedBoardLayoutAtom,
  resolvedUiScaleAtom,
  tabbedWindowsStateAtom,
  uiScalePrefAtom,
  windowsStateAtom,
} from "@/state/atoms";
import {
  BOARD_LAYOUT_LABELS,
  type BoardLayoutPreset,
  DEFAULT_SPLIT_NODE,
  DEFAULT_STACKED_NODE,
  DEFAULT_TABBED_NODE,
  parseBoardLayoutPreset,
  type ResolvedBoardLayout,
} from "@/utils/boardLayout";
import {
  parseUiScalePref,
  UI_SCALE_LABELS,
  UI_SCALE_OPTIONS,
  type UiScalePref,
} from "@/utils/uiScale";

function LayoutIcon({ layout, size = 15 }: { layout: ResolvedBoardLayout; size?: number }) {
  if (layout === "tabbed") return <IconLayoutColumns size={size} />;
  if (layout === "stacked") return <IconLayoutRows size={size} />;
  return <IconLayoutBoardSplit size={size} />;
}

interface PresetOption {
  id: BoardLayoutPreset;
  label: string;
  description: string;
  icon: typeof IconLayoutGrid;
}

const PRESET_OPTIONS: readonly PresetOption[] = [
  {
    id: "auto",
    label: "Auto",
    description:
      "Split on wide desktops, Board + Tabs on tablets & small laptops, Stacked on narrow screens",
    icon: IconLayoutGrid,
  },
  {
    id: "tabbed",
    label: "Board + Tabs (iPad / Laptop)",
    description: "2-column: Board left | Full-height tabbed panel right",
    icon: IconLayoutColumns,
  },
  {
    id: "split",
    label: "Split (3-Pane)",
    description: "Desktop: Board left | Tools top-right & Moves bottom-right",
    icon: IconLayoutBoardSplit,
  },
  {
    id: "stacked",
    label: "Stacked (Portrait / Mobile)",
    description: "1-column: Board top | Full-width tabbed panel bottom",
    icon: IconLayoutRows,
  },
];

export function LayoutMenu({ compact = false }: { compact?: boolean }) {
  const [opened, setOpened] = useState(false);
  const [rawPreset, setPreset] = useAtom(boardLayoutPresetAtom);
  const preset = parseBoardLayoutPreset(rawPreset);
  const resolvedLayout = useAtomValue(resolvedBoardLayoutAtom);
  const [rawUiScalePref, setUiScalePref] = useAtom(uiScalePrefAtom);
  const uiScalePref = parseUiScalePref(rawUiScalePref);
  const resolvedUiScale = useAtomValue(resolvedUiScaleAtom);
  const setWindowsState = useSetAtom(windowsStateAtom);
  const setTabbedWindowsState = useSetAtom(tabbedWindowsStateAtom);
  const setCompactWindowsState = useSetAtom(compactWindowsStateAtom);

  const resolvedLabel = BOARD_LAYOUT_LABELS[resolvedLayout];
  const tooltipLabel =
    preset === "auto" ? `Board Layout: Auto (${resolvedLabel})` : `Board Layout: ${resolvedLabel}`;

  const handleSelectPreset = (next: BoardLayoutPreset) => {
    setPreset(next);
    setOpened(false);
  };

  const handleResetSizes = () => {
    if (resolvedLayout === "stacked") {
      setCompactWindowsState({ currentNode: DEFAULT_STACKED_NODE });
    } else if (resolvedLayout === "tabbed") {
      setTabbedWindowsState({ currentNode: DEFAULT_TABBED_NODE });
    } else {
      setWindowsState({ currentNode: DEFAULT_SPLIT_NODE });
    }
    setOpened(false);
  };

  return (
    <Popover
      opened={opened}
      onChange={setOpened}
      width={330}
      position={compact ? "right-end" : "bottom-end"}
      shadow="lg"
      withArrow
    >
      <Popover.Target>
        {compact ? (
          <Tooltip label={tooltipLabel} position="right">
            <ActionIcon
              variant={preset !== "auto" ? "light" : "subtle"}
              color={preset !== "auto" ? "blue" : "gray"}
              size="lg"
              onClick={() => setOpened((o) => !o)}
              aria-label="Board layout"
            >
              <LayoutIcon layout={resolvedLayout} size={20} />
            </ActionIcon>
          </Tooltip>
        ) : (
          <Tooltip label={tooltipLabel} openDelay={400}>
            <Button
              size="compact-xs"
              variant={preset !== "auto" ? "light" : "subtle"}
              color={preset !== "auto" ? "blue" : "gray"}
              onClick={() => setOpened((o) => !o)}
              leftSection={<LayoutIcon layout={resolvedLayout} size={14} />}
              styles={{
                root: { transform: "none" },
                label: { fontWeight: 500, fontSize: "0.78rem" },
              }}
            >
              {preset === "auto" ? "Layout" : resolvedLabel}
            </Button>
          </Tooltip>
        )}
      </Popover.Target>

      <Popover.Dropdown>
        <Stack gap="xs">
          <Group justify="space-between" align="center">
            <Text fw={600} size="sm">
              Board Layout
            </Text>
            <Badge size="xs" variant="light">
              {resolvedLabel}
            </Badge>
          </Group>

          <Stack gap={4}>
            {PRESET_OPTIONS.map((option) => {
              const active = preset === option.id;
              const Icon = option.icon;
              return (
                <UnstyledButton
                  key={option.id}
                  onClick={() => handleSelectPreset(option.id)}
                  style={{
                    padding: "8px 10px",
                    borderRadius: "var(--mantine-radius-sm)",
                    border: active
                      ? "1px solid var(--mantine-primary-color-filled)"
                      : "1px solid var(--mantine-color-default-border)",
                    backgroundColor: active ? "var(--mantine-primary-color-light)" : "transparent",
                  }}
                >
                  <Group justify="space-between" wrap="nowrap" align="flex-start" gap="xs">
                    <Group gap="xs" wrap="nowrap" align="flex-start" style={{ minWidth: 0 }}>
                      <Icon size={16} style={{ marginTop: 2, flexShrink: 0 }} />
                      <Stack gap={2} style={{ minWidth: 0 }}>
                        <Text size="xs" fw={600} lh={1.3}>
                          {option.label}
                        </Text>
                        <Text size="xs" c="dimmed" lh={1.3}>
                          {option.id === "auto"
                            ? `Adapts to window size (currently ${resolvedLabel})`
                            : option.description}
                        </Text>
                      </Stack>
                    </Group>
                    {active && (
                      <IconCheck
                        size={15}
                        color="var(--mantine-primary-color-filled)"
                        style={{ marginTop: 2, flexShrink: 0 }}
                      />
                    )}
                  </Group>
                </UnstyledButton>
              );
            })}
          </Stack>

          <Divider />

          <Stack gap={6}>
            <Group justify="space-between" align="center">
              <Text fw={600} size="xs">
                UI Size &amp; Touch Targets
              </Text>
              <Text size="xs" c="dimmed">
                {uiScalePref === "auto"
                  ? `Auto (${UI_SCALE_LABELS[resolvedUiScale]})`
                  : UI_SCALE_LABELS[resolvedUiScale]}
              </Text>
            </Group>
            <SegmentedControl
              size="xs"
              fullWidth
              value={uiScalePref}
              onChange={(val) => setUiScalePref(val as UiScalePref)}
              data={UI_SCALE_OPTIONS.map((opt) => ({
                value: opt.value,
                label: opt.label,
              }))}
            />
          </Stack>

          <Divider />

          <Button
            size="xs"
            variant="subtle"
            color="gray"
            leftSection={<IconRotate size={14} />}
            onClick={handleResetSizes}
            fullWidth
          >
            Reset pane sizes
          </Button>
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

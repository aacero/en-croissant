import {
  ActionIcon,
  Alert,
  Badge,
  Box,
  Button,
  Divider,
  Group,
  Popover,
  SegmentedControl,
  Stack,
  Switch,
  Text,
  TextInput,
  Tooltip,
} from "@mantine/core";
import {
  IconAlertTriangle,
  IconBatteryCharging,
  IconBluetooth,
  IconBulb,
  IconCheck,
  IconChess,
  IconPlugConnected,
  IconPlugOff,
  IconUsb,
  IconWifi,
} from "@tabler/icons-react";
import { useState } from "react";
import { useEboardContext } from "@/eboard/EboardContext";
import type { AnalysisQuizMode, PhysicalOrientation } from "@/eboard/useEboard";

export function EboardMenu({ compact = false }: { compact?: boolean }) {
  const eboard = useEboardContext();
  const [opened, setOpened] = useState(false);
  const [wsInput, setWsInput] = useState(() => eboard?.prefs.evoWsUrl ?? "");

  if (!eboard) return null;

  const {
    status,
    syncState,
    prefs,
    effectiveFlipped,
    usbSupported,
    bleSupported,
    wsSupported,
    activeTarget,
    quizHintRevealed,
    revealQuizHint,
    connect,
    disconnect,
    updatePrefs,
  } = eboard;

  const isConnected = status.state === "connected";
  const isConnecting = status.state === "connecting";
  const isUnexpectedDisconnect =
    status.state === "disconnected" && Boolean(status.error);
  const isProblem = status.state === "error" || isUnexpectedDisconnect;
  const isMismatch =
    isConnected && syncState.kind === "mismatch" && syncState.diffSquares.length > 0;
  const isSynced = isConnected && syncState.kind === "synced";
  const isWaitingForBoard = isConnected && !activeTarget;

  const dotColor = isMismatch
    ? "var(--mantine-color-orange-5)"
    : isSynced
      ? "var(--mantine-color-green-5)"
      : isConnecting || isWaitingForBoard
        ? "var(--mantine-color-blue-5)"
        : isProblem
          ? "var(--mantine-color-red-5)"
          : "var(--mantine-color-dimmed)";

  const shortName = status.deviceName
    ? status.deviceName.replace(/^Chessnut\s*/i, "") || "Connected"
    : "Connected";

  const badgeLabel = isMismatch
    ? `Sync (${syncState.diffSquares.length})`
    : isSynced
      ? shortName
      : isWaitingForBoard
        ? `${shortName} (Idle)`
        : isConnected
          ? shortName
          : isConnecting
            ? "Connecting…"
            : isUnexpectedDisconnect
              ? "Disconnected"
              : status.state === "error"
                ? "Error"
                : "E-Board";

  const buttonColor = isMismatch
    ? "orange"
    : isSynced
      ? "green"
      : isProblem
        ? "red"
        : "gray";

  const activeTurn = activeTarget?.currentFen
    ? activeTarget.currentFen.trim().split(/\s+/)[1] === "b"
      ? "black"
      : "white"
    : null;
  const isPlayersQuizTurn =
    Boolean(activeTarget?.quizMode) &&
    activeTarget?.quizColor !== null &&
    activeTurn === activeTarget?.quizColor;
  const canRevealHint =
    isPlayersQuizTurn &&
    Boolean(activeTarget?.nextMainlineUci) &&
    !quizHintRevealed;

  return (
    <Popover
      opened={opened}
      onChange={(next) => {
        if (next) setWsInput(prefs.evoWsUrl);
        setOpened(next);
      }}
      width={330}
      position={compact ? "right-end" : "bottom-end"}
      shadow="lg"
      withArrow
    >
      <Popover.Target>
        {compact ? (
          <Tooltip label={`E-Board: ${badgeLabel}`} position="right">
            <ActionIcon
              variant={isConnected || isProblem ? "light" : "subtle"}
              color={buttonColor}
              size="lg"
              onClick={() => setOpened((o) => !o)}
              aria-label="E-Board connection"
            >
              <IconChess size="1.3rem" />
            </ActionIcon>
          </Tooltip>
        ) : (
          <Button
            size="compact-xs"
            variant={isConnected || isProblem ? "light" : "subtle"}
            color={buttonColor}
            onClick={() => setOpened((o) => !o)}
            leftSection={
              <Box
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: "50%",
                  backgroundColor: dotColor,
                }}
              />
            }
            styles={{
              root: { transform: "none" },
              label: { fontWeight: 500, fontSize: "0.78rem" },
            }}
          >
            {badgeLabel}
          </Button>
        )}
      </Popover.Target>

      <Popover.Dropdown>
        <Stack gap="xs">
          <Group justify="space-between" align="center">
            <Group gap={6}>
              <IconPlugConnected size={16} />
              <Text fw={600} size="sm">
                Chessnut E-Board
              </Text>
            </Group>
            <Group gap={6}>
              {status.batteryPct !== undefined && (
                <Badge
                  size="xs"
                  variant="light"
                  color={status.batteryPct < 20 ? "red" : "teal"}
                  leftSection={
                    status.charging ? <IconBatteryCharging size={11} /> : undefined
                  }
                >
                  {status.batteryPct}%
                </Badge>
              )}
              <Badge
                size="xs"
                color={
                  isMismatch
                    ? "orange"
                    : isSynced
                      ? "green"
                    : isConnecting
                      ? "blue"
                      : isProblem
                        ? "red"
                        : "gray"
                }
              >
                {status.state}
              </Badge>
            </Group>
          </Group>

          {status.deviceName && (
            <Text size="xs" c="dimmed">
              {status.deviceName}
              {status.transport ? ` (${status.transport.toUpperCase()})` : ""}
            </Text>
          )}

          {isProblem && status.error && (
            <Alert color="red" p="xs" icon={<IconAlertTriangle size={14} />}>
              <Stack gap={6}>
                <Text size="xs">{status.error}</Text>
                {wsSupported && prefs.evoWsUrl && (
                  <Button
                    size="compact-xs"
                    color="red"
                    variant="light"
                    leftSection={<IconWifi size={12} />}
                    onClick={() => void connect("ws", prefs.evoWsUrl)}
                  >
                    Reconnect Evo
                  </Button>
                )}
              </Stack>
            </Alert>
          )}

          {isConnected && (
            <Alert
              color={isMismatch ? "orange" : isSynced ? "green" : "blue"}
              p="xs"
              icon={
                isMismatch ? (
                  <IconAlertTriangle size={14} />
                ) : isSynced ? (
                  <IconCheck size={14} />
                ) : (
                  <IconChess size={14} />
                )
              }
            >
              {isWaitingForBoard ? (
                <Text size="xs">
                  Connected — open an Analysis, Play, Practice, or Puzzle board to sync.
                </Text>
              ) : isMismatch ? (
                <Text size="xs">
                  {syncState.diffSquares.length > 12 ? (
                    <>
                      <b>{syncState.diffSquares.length} squares</b> differ from screen (
                      {syncState.diffSquares.slice(0, 8).join(", ")}…)
                    </>
                  ) : (
                    <>
                      Fix squares: <b>{syncState.diffSquares.join(", ")}</b>
                    </>
                  )}
                </Text>
              ) : isSynced ? (
                <Text size="xs">Physical board synced with screen</Text>
              ) : (
                <Text size="xs">Connected — waiting for board placement…</Text>
              )}
            </Alert>
          )}

          {canRevealHint && (
            <Button
              size="xs"
              variant="light"
              color="yellow"
              leftSection={<IconBulb size={14} />}
              onClick={revealQuizHint}
            >
              Reveal Hint (or lift King 1s)
            </Button>
          )}

          <Divider />

          {isConnected || isConnecting ? (
            <Button
              size="xs"
              color="red"
              variant="light"
              leftSection={<IconPlugOff size={14} />}
              onClick={() => void disconnect()}
              fullWidth
            >
              Disconnect
            </Button>
          ) : (
            <Stack gap="xs">
              <Group grow gap="xs">
                <Tooltip
                  label={
                    usbSupported
                      ? "Connect Chessnut via USB (WebHID)"
                      : "WebHID requires Chromium over HTTPS or localhost"
                  }
                >
                  <Button
                    size="xs"
                    variant="default"
                    leftSection={<IconUsb size={14} />}
                    disabled={!usbSupported}
                    onClick={() => void connect("usb")}
                  >
                    USB
                  </Button>
                </Tooltip>
                <Tooltip
                  label={
                    bleSupported
                      ? "Connect Chessnut via Bluetooth (Web Bluetooth)"
                      : "Web Bluetooth requires Chromium over HTTPS or localhost"
                  }
                >
                  <Button
                    size="xs"
                    variant="default"
                    leftSection={<IconBluetooth size={14} />}
                    disabled={!bleSupported}
                    onClick={() => void connect("ble")}
                  >
                    Bluetooth
                  </Button>
                </Tooltip>
              </Group>

              <Group gap={6} align="flex-end">
                <TextInput
                  size="xs"
                  label="Chessnut Evo WebSocket"
                  placeholder="wss://host.ts.net:8889 or ws://ip:8888"
                  value={wsInput}
                  onChange={(e) => setWsInput(e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && wsInput.trim()) {
                      void connect("ws", wsInput.trim());
                    }
                  }}
                  style={{ flex: 1 }}
                />
                <Button
                  size="xs"
                  variant="light"
                  leftSection={<IconWifi size={14} />}
                  disabled={!wsSupported || !wsInput.trim()}
                  onClick={() => void connect("ws", wsInput.trim())}
                >
                  Evo
                </Button>
              </Group>
            </Stack>
          )}

          <Divider />

          <Stack gap={6}>
            <Switch
              size="xs"
              label="Board LEDs"
              checked={prefs.ledsEnabled}
              onChange={(e) =>
                updatePrefs({ ledsEnabled: e.currentTarget.checked })
              }
            />
            <Switch
              size="xs"
              label="Guide next mainline move"
              checked={prefs.guideNextMove}
              onChange={(e) =>
                updatePrefs({ guideNextMove: e.currentTarget.checked })
              }
            />
            <Switch
              size="xs"
              label="E-board audio cues"
              checked={prefs.soundEnabled}
              onChange={(e) =>
                updatePrefs({ soundEnabled: e.currentTarget.checked })
              }
            />
            <Switch
              size="xs"
              label="Disconnect alert sound"
              checked={prefs.disconnectSoundEnabled}
              disabled={!prefs.soundEnabled}
              onChange={(e) =>
                updatePrefs({ disconnectSoundEnabled: e.currentTarget.checked })
              }
            />
          </Stack>

          <Divider />

          <Stack gap={4}>
            <Group justify="space-between" align="center">
              <Text size="xs" fw={500}>
                Physical board bottom
              </Text>
              {prefs.orientation === "auto" && (
                <Badge size="xs" variant="light" color="blue">
                  {effectiveFlipped ? "Black" : "White"}
                </Badge>
              )}
            </Group>
            <SegmentedControl
              size="xs"
              fullWidth
              value={prefs.orientation}
              onChange={(val) =>
                updatePrefs({ orientation: val as PhysicalOrientation })
              }
              data={[
                { label: "White", value: "white" },
                { label: "Black", value: "black" },
                { label: "Auto", value: "auto" },
              ]}
            />
            <Text size="11px" c="dimmed">
              Auto matches the on-screen board orientation (handy for mixed White/Black
              puzzles).
            </Text>
          </Stack>

          <Divider />

          <Stack gap={4}>
            <Group justify="space-between" align="center">
              <Text size="xs" fw={500}>
                Guess the Move (Analysis Quiz)
              </Text>
              {prefs.analysisQuiz !== "off" && (
                <Badge size="xs" variant="light" color="yellow">
                  {prefs.analysisQuiz}
                </Badge>
              )}
            </Group>
            <SegmentedControl
              size="xs"
              fullWidth
              value={prefs.analysisQuiz}
              onChange={(val) =>
                updatePrefs({ analysisQuiz: val as AnalysisQuizMode })
              }
              data={[
                { label: "Off", value: "off" },
                { label: "White", value: "white" },
                { label: "Black", value: "black" },
              ]}
            />
            <Text size="11px" c="dimmed">
              Hides guide LEDs on your turn (opponent moves still guide if enabled). Lift
              your King 1s to reveal a hint.
            </Text>
          </Stack>
        </Stack>
      </Popover.Dropdown>
    </Popover>
  );
}

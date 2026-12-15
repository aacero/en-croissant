import { CloseButton, Group, Input, type InputWrapperProps, Text } from "@mantine/core";

function FileInput({
  label,
  description,
  filename,
  onClick,
  onClear,
  withAsterisk,
  disabled,
  ...props
}: {
  label?: string;
  description?: string;
  filename: string | null;
  onClick: () => void;
  onClear?: () => void;
  withAsterisk?: boolean;
  disabled?: boolean;
} & Omit<InputWrapperProps, "children">) {
  return (
    <Input.Wrapper withAsterisk={withAsterisk} label={label} description={description} {...props}>
      <Group gap="xs" wrap="nowrap">
        <Input
          component="button"
          type="button"
          onClick={onClick}
          disabled={disabled}
          style={{ flex: 1, minWidth: 0 }}
        >
          <Text lineClamp={1}>{filename}</Text>
        </Input>
        {onClear && filename && !disabled && (
          <CloseButton
            size="sm"
            aria-label="Clear selected file"
            title="Clear selected file"
            onClick={onClear}
          />
        )}
      </Group>
    </Input.Wrapper>
  );
}

export default FileInput;

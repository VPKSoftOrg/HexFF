import { faPen, faSliders } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { Button, Input, Popover, Typography } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { DataInPosition, DataType, EditableDataType } from "../../../utilities/app/TauriWrappers";
import type { CommonProps } from "../../Types";
import { ByteOrderSwitch } from "./ByteOrderSwitch";
import { DataTypePicker } from "./DataTypePicker";
import { dataInspectorRows, type InspectorSettings, isEditableDataType } from "./InspectorSettings";

/**
 * The props for the {@link DataInspectorView} component.
 */
type DataInspectorViewProps = {
    /** The values at the cursor; `undefined` at the end of the file. */
    value: DataInPosition | undefined;
    /** The cursor offset; moving the cursor ends editing a value. */
    cursor: number;
    settings: InspectorSettings;
    onSettingsChange: (changes: Partial<InspectorSettings>) => void;
    /** Occurs when the pointer enters a row with a value (its length in bytes) or leaves the rows (`null`). */
    onHoverLength: (length: number | null) => void;
    /** Occurs when the user clicks a value to copy it. */
    onCopy: (text: string) => void;
    /**
     * Occurs when the user writes an edited value.
     * @returns `null` when the value was written, otherwise the message telling why it wasn't.
     */
    onEdit: (type: EditableDataType, text: string) => Promise<string | null>;
} & CommonProps;

/** A value being edited. */
type EditState = {
    type: EditableDataType;
    text: string;
    /** The message telling why the value was refused. */
    error: string | null;
    /** A value indicating whether the value is being written. */
    busy: boolean;
};

/**
 * The height the type picker popover needs besides the type list (title, padding, buttons) plus a margin
 * to the window edge, in pixels.
 */
const PICKER_CHROME_HEIGHT = 110;

/** The smallest height of the type picker's list; below that the popover may cover the window edge. */
const PICKER_MIN_LIST_HEIGHT = 120;

/**
 * Shows the bytes at the cursor interpreted as the types the user has chosen. Numbers, characters and
 * GUIDs can be edited with the button at the end of their row.
 * @param param0 The component props: {@link DataInspectorViewProps}.
 * @returns A component.
 */
let DataInspectorView = ({
    className, //
    value,
    cursor,
    settings,
    onSettingsChange,
    onHoverLength,
    onCopy,
    onEdit,
}: DataInspectorViewProps) => {
    const { translate } = useTranslate();
    const { bigEndian, hiddenDataTypes } = settings;
    const [editing, setEditing] = React.useState<EditState | null>(null);
    const [pickerOpen, setPickerOpen] = React.useState(false);
    const [pickerListHeight, setPickerListHeight] = React.useState<number>();
    const pickerButtonRef = React.useRef<HTMLButtonElement>(null);

    // The picker opens beside its button going down, so its list fits in the space below the button
    // and scrolls in a small window.
    React.useEffect(() => {
        if (!pickerOpen) {
            return;
        }
        const update = () => {
            const top = pickerButtonRef.current?.getBoundingClientRect().top ?? 0;
            setPickerListHeight(Math.max(PICKER_MIN_LIST_HEIGHT, window.innerHeight - top - PICKER_CHROME_HEIGHT));
        };
        update();
        window.addEventListener("resize", update);
        return () => window.removeEventListener("resize", update);
    }, [pickerOpen]);

    const rows = React.useMemo(
        () => dataInspectorRows(bigEndian, hiddenDataTypes, translate),
        [bigEndian, hiddenDataTypes, translate]
    );

    // A value typed for one position or byte order isn't meant for another.
    // biome-ignore lint/correctness/useExhaustiveDependencies: Runs when the cursor or the byte order changes.
    React.useEffect(() => {
        setEditing(null);
    }, [bigEndian, cursor]);

    const onBigEndianChange = React.useCallback(
        (checked: boolean) => onSettingsChange({ bigEndian: checked }),
        [onSettingsChange]
    );

    const onHiddenChange = React.useCallback(
        (hidden: DataType[]) => onSettingsChange({ hiddenDataTypes: hidden }),
        [onSettingsChange]
    );

    const onMouseLeave = React.useCallback(() => onHoverLength(null), [onHoverLength]);

    const onEditChange = React.useCallback((event: React.ChangeEvent<HTMLInputElement>) => {
        const text = event.target.value;
        setEditing(current => current && { ...current, text, error: null });
    }, []);

    const cancelEdit = React.useCallback(() => {
        setEditing(current => (current?.busy ? current : null));
    }, []);

    const commitEdit = React.useCallback(async () => {
        if (!editing || editing.busy) {
            return;
        }
        const { type, text } = editing;
        setEditing({ ...editing, busy: true });
        const error = await onEdit(type, text);
        // Keep the editor open with the message, unless editing ended meanwhile.
        setEditing(current => (current?.type === type && error ? { ...current, busy: false, error } : null));
    }, [editing, onEdit]);

    const onEditKeyDown = React.useCallback(
        (event: React.KeyboardEvent) => {
            if (event.key === "Enter") {
                event.preventDefault();
                void commitEdit();
            } else if (event.key === "Escape") {
                event.preventDefault();
                cancelEdit();
            }
        },
        [cancelEdit, commitEdit]
    );

    return (
        <div className={classNames(DataInspectorView.name, className)}>
            <div className="DataInspectorToolbar">
                <ByteOrderSwitch bigEndian={bigEndian} onChange={onBigEndianChange} />
                <Popover
                    trigger="click"
                    placement="leftTop"
                    open={pickerOpen}
                    onOpenChange={setPickerOpen}
                    title={translate("dataInspectorTypes")}
                    content={
                        <DataTypePicker
                            hidden={hiddenDataTypes}
                            onChange={onHiddenChange}
                            maxHeight={pickerListHeight}
                        />
                    }
                >
                    <Button
                        ref={pickerButtonRef}
                        size="small"
                        type="text"
                        icon={<FontAwesomeIcon icon={faSliders} />}
                        title={translate("dataInspectorTypes")}
                        aria-label={translate("dataInspectorTypes")}
                    />
                </Popover>
            </div>
            <table className="DataTable" onMouseLeave={onMouseLeave}>
                <tbody>
                    {rows.map(({ type, label }) => {
                        // A null value: not enough bytes left in the file, or not a valid value of the type.
                        const item = value?.[type] ?? null;
                        const edited = editing?.type === type ? editing : null;
                        const editable = isEditableDataType(type);
                        return (
                            <tr
                                key={type}
                                className={classNames("DataRow", { HasValue: item !== null && !edited })}
                                title={item && !edited ? translate("clickToCopy") : undefined}
                                onMouseEnter={() => onHoverLength(item?.length ?? null)}
                                onClick={item && !edited ? () => onCopy(item.text) : undefined}
                            >
                                <th className="DataLabel">{label}</th>
                                {edited ? (
                                    <td className="DataEditor" colSpan={2}>
                                        <Input
                                            size="small"
                                            autoFocus
                                            value={edited.text}
                                            readOnly={edited.busy}
                                            status={edited.error ? "error" : undefined}
                                            title={translate("editValueHint")}
                                            aria-label={`${translate("editValue")}: ${label}`}
                                            onChange={onEditChange}
                                            onKeyDown={onEditKeyDown}
                                            onBlur={cancelEdit}
                                        />
                                        {edited.error && (
                                            <Typography.Text type="danger" className="DataEditError">
                                                {edited.error}
                                            </Typography.Text>
                                        )}
                                    </td>
                                ) : (
                                    <>
                                        <td className="DataValue">{item?.text ?? ""}</td>
                                        <td className="DataAction">
                                            {editable && (
                                                <Button
                                                    className="DataEditButton"
                                                    size="small"
                                                    type="text"
                                                    icon={<FontAwesomeIcon icon={faPen} />}
                                                    title={translate("editValue")}
                                                    aria-label={`${translate("editValue")}: ${label}`}
                                                    onClick={event => {
                                                        event.stopPropagation();
                                                        setEditing({
                                                            type,
                                                            text: item?.text ?? "",
                                                            error: null,
                                                            busy: false,
                                                        });
                                                    }}
                                                />
                                            )}
                                        </td>
                                    </>
                                )}
                            </tr>
                        );
                    })}
                </tbody>
            </table>
        </div>
    );
};

DataInspectorView = styled(DataInspectorView)`
    width: 100%;
    .DataInspectorToolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }
    .DataTable {
        width: 100%;
        border-collapse: collapse;
    }
    .DataRow.HasValue {
        cursor: copy;
    }
    .DataRow:hover {
        background-color: var(--hex-inspect-bg);
    }
    .DataLabel {
        text-align: left;
        font-weight: bolder;
        white-space: nowrap;
        padding: 1px 12px 1px 2px;
        vertical-align: top;
    }
    .DataValue {
        width: 100%;
        text-align: right;
        font-family: monospace;
        // Long values (e.g. 128-bit integers) wrap instead of widening the panel.
        word-break: break-all;
        padding: 1px 2px;
    }
    .DataAction {
        width: 24px;
        padding: 0;
        vertical-align: top;
    }
    // The edit button shows on the hovered row, or when it has the keyboard focus.
    .DataEditButton {
        height: 20px;
        visibility: hidden;
    }
    .DataRow:hover .DataEditButton,
    .DataEditButton:focus-visible {
        visibility: visible;
    }
    .DataEditor {
        padding: 1px 2px;
        input {
            font-family: monospace;
            text-align: right;
        }
    }
    .DataEditError {
        display: block;
        font-size: 0.85em;
        white-space: normal;
    }
`;

export { DataInspectorView };

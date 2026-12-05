import { Checkbox, Select, Tooltip } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { TextCell, TextInspectorEncoding } from "../../../utilities/app/TauriWrappers";
import type { CommonProps } from "../../Types";
import { BYTES_PER_ROW, type ByteRange } from "../HexView/HexNavigation";
import { ByteOrderSwitch } from "./ByteOrderSwitch";
import { encodingUnit, type InspectorSettings, TEXT_ENCODINGS } from "./InspectorSettings";

/** Decoded text cells starting at `offset`, one per byte. */
export type LoadedText = { offset: number; cells: TextCell[] };

/**
 * The props for the {@link TextInspectorView} component.
 */
type TextInspectorViewProps = {
    /** The offset of the first shown byte, at the start of a row. */
    offset: number;
    rows: number;
    fileSize: number;
    text: LoadedText | null;
    cursor: number;
    selection: ByteRange | null;
    settings: InspectorSettings;
    onSettingsChange: (changes: Partial<InspectorSettings>) => void;
    /** Occurs when the user clicks a cell; `shift` extends the selection. */
    onCellPointer: (offset: number, shift: boolean) => void;
} & CommonProps;

const encodingOptions = TEXT_ENCODINGS.map(({ value, label }) => ({ value, label }));

/** The cell text of a byte: `null` (not decodable or a control character) shows as a dimmed dot. */
const cellText = (text: LoadedText | null, offset: number): TextCell | undefined => {
    if (!text || offset < text.offset || offset >= text.offset + text.cells.length) {
        return undefined;
    }
    return text.cells[offset - text.offset];
};

/**
 * Shows the visible rows of the hex view decoded as text in the chosen encoding. The cursor and the
 * selection are shown as in the hex grid, and clicking a cell moves the cursor there.
 * @param param0 The component props: {@link TextInspectorViewProps}.
 * @returns A component.
 */
let TextInspectorView = ({
    className, //
    offset,
    rows,
    fileSize,
    text,
    cursor,
    selection,
    settings,
    onSettingsChange,
    onCellPointer,
}: TextInspectorViewProps) => {
    const { translate } = useTranslate();
    const hasUnits = encodingUnit(settings.textEncoding) > 1;

    const onEncodingChange = React.useCallback(
        (value: TextInspectorEncoding) => onSettingsChange({ textEncoding: value }),
        [onSettingsChange]
    );

    const onBigEndianChange = React.useCallback(
        (checked: boolean) => onSettingsChange({ bigEndian: checked }),
        [onSettingsChange]
    );

    const onMouseDown = React.useCallback(
        (event: React.MouseEvent) => {
            const cell = (event.target as HTMLElement).closest<HTMLElement>("[data-offset]");
            if (event.button === 0 && cell) {
                event.preventDefault();
                onCellPointer(Number(cell.dataset.offset), event.shiftKey);
            }
        },
        [onCellPointer]
    );

    const tableRows: React.ReactNode[] = [];
    for (let row = 0; row < rows; row++) {
        const cells: React.ReactNode[] = [];
        for (let column = 0; column < BYTES_PER_ROW; column++) {
            const cellOffset = offset + row * BYTES_PER_ROW + column;
            if (cellOffset >= fileSize) {
                cells.push(<td key={column} />);
                continue;
            }
            const value = cellText(text, cellOffset);
            cells.push(
                <td
                    key={column}
                    data-offset={cellOffset}
                    className={classNames({
                        Cursor: cellOffset === cursor,
                        Selected: selection !== null && cellOffset >= selection.start && cellOffset <= selection.end,
                        NotPrintable: value === null,
                    })}
                >
                    {value === null ? "." : value}
                </td>
            );
        }
        tableRows.push(<tr key={row}>{cells}</tr>);
    }

    return (
        <div className={classNames(TextInspectorView.name, className)}>
            <div className="TextInspectorOption">
                <div className="TextInspectorLabel">{translate("characterEncoding")}</div>
                <Select
                    className="TextInspectorEncoding"
                    size="small"
                    showSearch={{ optionFilterProp: "label" }}
                    value={settings.textEncoding}
                    onChange={onEncodingChange}
                    options={encodingOptions}
                />
            </div>
            <div className="TextInspectorOption">
                <ByteOrderSwitch bigEndian={settings.bigEndian} onChange={onBigEndianChange} disabled={!hasUnits} />
                <Tooltip title={translate("alignToCursorHint")}>
                    <Checkbox
                        checked={settings.alignToCursor}
                        disabled={!hasUnits}
                        onChange={e => onSettingsChange({ alignToCursor: e.target.checked })}
                    >
                        {translate("alignToCursor")}
                    </Checkbox>
                </Tooltip>
            </div>
            <table className="TextTable" onMouseDown={onMouseDown}>
                <tbody>{tableRows}</tbody>
            </table>
        </div>
    );
};

TextInspectorView = styled(TextInspectorView)`
    // Fill the inspector panel; a fixed width overflows it when its vertical scrollbar shows.
    width: 100%;
    .TextInspectorOption {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        margin-bottom: 4px;
    }
    .TextInspectorLabel {
        white-space: nowrap;
    }
    .TextInspectorEncoding {
        flex: 1;
        min-width: 0;
    }
    .TextTable {
        width: 100%;
        // Equal columns, so wide characters (CJK, emoji) can't push the others out of line.
        table-layout: fixed;
        border-collapse: collapse;
        font-family: monospace;
        font-size: 0.8rem;
        user-select: none;
        cursor: default;
    }
    .TextTable td {
        height: 1.4em;
        padding: 0;
        text-align: center;
        overflow: hidden;
        white-space: pre;
    }
    .TextTable .NotPrintable {
        opacity: 0.4;
    }
    .TextTable .Selected {
        background-color: var(--hex-selection-bg);
    }
    .TextTable .Cursor {
        outline: 1px solid var(--hex-cursor-bg);
        outline-offset: -1px;
    }
`;

export { TextInspectorView };

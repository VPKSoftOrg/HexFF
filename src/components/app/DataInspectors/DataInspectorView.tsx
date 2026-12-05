import { faSliders } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { Button, Popover } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { DataInPosition, DataType } from "../../../utilities/app/TauriWrappers";
import type { CommonProps } from "../../Types";
import { ByteOrderSwitch } from "./ByteOrderSwitch";
import { DataTypePicker } from "./DataTypePicker";
import { dataInspectorRows, type InspectorSettings } from "./InspectorSettings";

/**
 * The props for the {@link DataInspectorView} component.
 */
type DataInspectorViewProps = {
    /** The values at the cursor; `undefined` at the end of the file. */
    value: DataInPosition | undefined;
    settings: InspectorSettings;
    onSettingsChange: (changes: Partial<InspectorSettings>) => void;
    /** Occurs when the pointer enters a row with a value (its length in bytes) or leaves the rows (`null`). */
    onHoverLength: (length: number | null) => void;
    /** Occurs when the user clicks a value to copy it. */
    onCopy: (text: string) => void;
} & CommonProps;

/**
 * Shows the bytes at the cursor interpreted as the types the user has chosen.
 * @param param0 The component props: {@link DataInspectorViewProps}.
 * @returns A component.
 */
let DataInspectorView = ({
    className, //
    value,
    settings,
    onSettingsChange,
    onHoverLength,
    onCopy,
}: DataInspectorViewProps) => {
    const { translate } = useTranslate();
    const { bigEndian, hiddenDataTypes } = settings;

    const rows = React.useMemo(
        () => dataInspectorRows(bigEndian, hiddenDataTypes, translate),
        [bigEndian, hiddenDataTypes, translate]
    );

    const onBigEndianChange = React.useCallback(
        (checked: boolean) => onSettingsChange({ bigEndian: checked }),
        [onSettingsChange]
    );

    const onHiddenChange = React.useCallback(
        (hidden: DataType[]) => onSettingsChange({ hiddenDataTypes: hidden }),
        [onSettingsChange]
    );

    const onMouseLeave = React.useCallback(() => onHoverLength(null), [onHoverLength]);

    return (
        <div className={classNames(DataInspectorView.name, className)}>
            <div className="DataInspectorToolbar">
                <ByteOrderSwitch bigEndian={bigEndian} onChange={onBigEndianChange} />
                <Popover
                    trigger="click"
                    placement="leftTop"
                    title={translate("dataInspectorTypes")}
                    content={<DataTypePicker hidden={hiddenDataTypes} onChange={onHiddenChange} />}
                >
                    <Button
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
                        return (
                            <tr
                                key={type}
                                className={classNames("DataRow", { HasValue: item !== null })}
                                title={item ? translate("clickToCopy") : undefined}
                                onMouseEnter={() => onHoverLength(item?.length ?? null)}
                                onClick={item ? () => onCopy(item.text) : undefined}
                            >
                                <th className="DataLabel">{label}</th>
                                <td className="DataValue">{item?.text ?? ""}</td>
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
`;

export { DataInspectorView };

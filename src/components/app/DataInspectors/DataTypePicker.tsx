import { Button, Checkbox } from "antd";
import classNames from "classnames";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { DataType } from "../../../utilities/app/TauriWrappers";
import type { CommonProps } from "../../Types";
import { DEFAULT_HIDDEN_DATA_TYPES, dataTypeGroups, dataTypeLabel } from "./InspectorSettings";

/**
 * The props for the {@link DataTypePicker} component.
 */
type DataTypePickerProps = {
    /** The types that are not shown. */
    hidden: readonly DataType[];
    /** Occurs when the user changes the shown types. */
    onChange: (hidden: DataType[]) => void;
    /** The largest height of the type list in pixels; it scrolls beyond that. */
    maxHeight?: number;
} & CommonProps;

/** The type groups; they don't change. */
const groups = dataTypeGroups();

/**
 * Checkboxes for choosing which types the data inspector shows.
 * @param param0 The component props: {@link DataTypePickerProps}.
 * @returns A component.
 */
let DataTypePicker = ({
    className, //
    hidden,
    onChange,
    maxHeight,
}: DataTypePickerProps) => {
    const { translate } = useTranslate();
    const hiddenSet = new Set(hidden);

    const toggle = (type: DataType, shown: boolean) => {
        const others = hidden.filter(t => t !== type);
        onChange(shown ? others : [...others, type]);
    };

    return (
        <div className={classNames(DataTypePicker.name, className)}>
            <div className="DataTypeGroups" style={{ maxHeight }}>
                {groups.map(({ group, labelKey, types }) => (
                    <div key={group} className="DataTypeGroup">
                        <div className="DataTypeGroupLabel">{translate(labelKey)}</div>
                        {types.map(type => (
                            <Checkbox
                                key={type}
                                checked={!hiddenSet.has(type)}
                                onChange={e => toggle(type, e.target.checked)}
                            >
                                {dataTypeLabel(type, translate)}
                            </Checkbox>
                        ))}
                    </div>
                ))}
            </div>
            <div className="DataTypeButtons">
                <Button size="small" onClick={() => onChange([])}>
                    {translate("showAllTypes")}
                </Button>
                <Button size="small" onClick={() => onChange([...DEFAULT_HIDDEN_DATA_TYPES])}>
                    {translate("defaultTypes")}
                </Button>
            </div>
        </div>
    );
};

DataTypePicker = styled(DataTypePicker)`
    display: flex;
    flex-direction: column;
    gap: 8px;
    .DataTypeGroups {
        display: grid;
        grid-template-columns: repeat(3, auto);
        gap: 8px 24px;
        // Scroll in a small window instead of running past its edge; the buttons stay visible.
        max-height: 70vh;
        overflow-y: auto;
        padding-right: 4px;
    }
    .DataTypeGroup {
        display: flex;
        flex-direction: column;
    }
    .DataTypeGroupLabel {
        font-weight: bolder;
        margin-bottom: 2px;
    }
    .DataTypeButtons {
        display: flex;
        gap: 8px;
    }
`;

export { DataTypePicker };

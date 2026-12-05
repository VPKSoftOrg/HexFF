import { Switch, Tooltip } from "antd";
import classNames from "classnames";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { CommonProps } from "../../Types";

/**
 * The props for the {@link ByteOrderSwitch} component.
 */
type ByteOrderSwitchProps = {
    /** A value indicating whether multi-byte values are read in big-endian order. */
    bigEndian: boolean;
    /** Occurs when the user changes the byte order. */
    onChange: (bigEndian: boolean) => void;
    /** A value indicating whether the shown values have no byte order, so the switch has no effect. */
    disabled?: boolean;
} & CommonProps;

/**
 * The byte order switch shared by the inspectors.
 * @param param0 The component props: {@link ByteOrderSwitchProps}.
 * @returns A component.
 */
let ByteOrderSwitch = ({
    className, //
    bigEndian,
    onChange,
    disabled = false,
}: ByteOrderSwitchProps) => {
    const { translate } = useTranslate();

    return (
        <Tooltip title={disabled ? translate("noByteOrder") : undefined}>
            <label className={classNames(ByteOrderSwitch.name, className)}>
                <span className="ByteOrderSwitchLabel">{translate("bigEndian")}</span>
                <Switch //
                    size="small"
                    checked={bigEndian}
                    onChange={onChange}
                    disabled={disabled}
                />
            </label>
        </Tooltip>
    );
};

ByteOrderSwitch = styled(ByteOrderSwitch)`
    display: inline-flex;
    align-items: center;
    gap: 10px;
    margin: 4px 0;
    .ByteOrderSwitchLabel {
        white-space: nowrap;
    }
`;

export { ByteOrderSwitch };

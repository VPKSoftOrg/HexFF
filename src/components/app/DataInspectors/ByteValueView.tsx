import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { DataInPositionResult } from "../../../utilities/app/TauriWrappers";
import type { CommonProps } from "../../Types";
import { dataInspectorRows } from "./ByteOrder";

/**
 * The props for the {@link ByteValueView} component.
 */
type ByteValueViewProps = {
    value: DataInPositionResult | undefined;
    bigEndian: boolean;
} & CommonProps;

/**
 * A component to visualize different data from file position.
 * @param param0 The component props: {@link ByteValueViewProps}.
 * @returns A component.
 */
let ByteValueView = ({
    className, //
    value,
    bigEndian,
}: ByteValueViewProps) => {
    const rows = React.useMemo(() => dataInspectorRows(bigEndian), [bigEndian]);

    return (
        <table //
            className={classNames(ByteValueView.name, className)}
        >
            <tbody //
                className="TableBody"
            >
                {rows.map(row => (
                    <tr className="DataRow" key={row.key.replace(/_(le|be)_/, "_")}>
                        <td className="DataCellHeader">{row.label}</td>
                        {/* A null value means there are not enough bytes left in the file for the type. */}
                        <td className="DataCell">{value?.[row.key] ?? ""}</td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
};

ByteValueView = styled(ByteValueView)`
    display: flex;
    width: 100%;
    .TableBody {
        width: 100%;
    }
    .DataRow {
        width: 100%;
    }
    .DataCellHeader {
        font-weight: bolder;
        white-space: nowrap;
    }
    .DataCell {
        text-align: right;
        width: 100%;
    }
`;

export { ByteValueView };

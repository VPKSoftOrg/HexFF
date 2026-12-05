import { Select } from "antd";
import classNames from "classnames";
import type { JSX } from "react";
import * as React from "react";
import { styled } from "styled-components";
import { useTranslate } from "../../../localization/Localization";
import type { TextDataInPosition } from "../../../utilities/app/TauriWrappers";
import { CharacterMode, type CommonProps, encodingLookupOptions } from "../../Types";
import { BYTES_PER_ROW as columns } from "../HexView/HexNavigation";
import { encodingHasByteOrder } from "./ByteOrder";
import { ByteOrderSwitch } from "./ByteOrderSwitch";

/**
 * The props for the {@link TextValueView} component.
 */
type TextValueViewProps = {
    rows: number;
    value: TextDataInPosition | undefined;
    /** A value indicating whether UTF-16 and UTF-32 are decoded in big-endian order. */
    bigEndian: boolean;
    /** Occurs when the user changes the byte order. */
    onBigEndianChange: (bigEndian: boolean) => void;
} & CommonProps;

/**
 * A component to visualize a byte array in a table as text with different encodings.
 * @param param0 The component props: {@link TextValueViewProps}.
 * @returns A component.
 */
let TextValueView = ({
    className, //
    rows,
    value,
    bigEndian,
    onBigEndianChange,
}: TextValueViewProps) => {
    const [characterMode, setCharacterMode] = React.useState(CharacterMode.Ascii);
    const { translate } = useTranslate();

    const tableMemo = React.useMemo(() => {
        const result: JSX.Element[] = [];
        // Create an array with the length of columns.
        const columnMap = Array.from({ length: columns }).fill(0);
        for (let i = 0; i < rows; i++) {
            result.push(
                <tr key={i}>
                    {columnMap.map((_, j: number) => {
                        return <td key={j}>{getCharCode(value, i * columns + j, bigEndian, characterMode)}</td>;
                    })}
                </tr>
            );
        }
        return result;
    }, [bigEndian, characterMode, rows, value]);

    return (
        <div //
            className={classNames(TextValueView.name, className)}
        >
            <div className="EncodingSelect">
                <div className="EncodingSelectLabel">{translate("characterEncoding")}</div>
                <Select //
                    className="EncodingSelectSelect"
                    value={characterMode}
                    onChange={setCharacterMode}
                    options={encodingLookupOptions}
                />
            </div>
            <ByteOrderSwitch //
                bigEndian={bigEndian}
                onChange={onBigEndianChange}
                disabled={!encodingHasByteOrder(characterMode)}
            />
            <table className="TextValueTable">
                <tbody>{tableMemo}</tbody>
            </table>
        </div>
    );
};

const getCharCode = (
    value: TextDataInPosition | undefined,
    position: number,
    bigEndian: boolean,
    characterMode: CharacterMode
) => {
    switch (characterMode) {
        case CharacterMode.Ascii: {
            const result = value?.text_ascii[position];
            return result;
        }
        case CharacterMode.Utf8: {
            // UTF-8 has no byte order.
            return value?.text_utf8[position];
        }
        case CharacterMode.Utf16: {
            const result = bigEndian ? value?.text_be_utf16[position] : value?.text_le_utf16[position];
            return result;
        }
        case CharacterMode.Utf32: {
            const result = bigEndian ? value?.text_be_utf32[position] : value?.text_le_utf32[position];
            return result;
        }
    }
};

TextValueView = styled(TextValueView)`
    // Fill the inspector panel; a fixed width overflows it when its vertical scrollbar shows.
    width: 100%;
    flex-direction: column;
    .TextValueTable {
        width: 100%;
        font-family: monospace;
        font-size: 0.8rem;
    }
    .EncodingSelect {
        display: flex;
        width: 100%;
        gap: 10px;
    }
    .EncodingSelectLabel {
        align-self: center;
        width: auto;
        text-wrap: nowrap;
    }
    .EncodingSelectSelect {
        width: 100%;
    }
`;

export { TextValueView };

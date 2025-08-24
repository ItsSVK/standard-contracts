// SPDX-License-Identifier: MIT
pragma solidity 0.8.26;

/*
  UniversalNFTSolana.sol

  Adapter contract to handle cross-chain NFT messages originating from Solana.
  - Uses ABI-decoding for payloads (must match how Solana program encodes messages)
  - Expects a canonical bytes32 origin token id generated on Solana
  - Maps origin bytes32 -> local ERC721 numeric id to maintain ERC721 numeric ids
  - Prevents replay by tracking processed origin token ids
  - Integrates with existing UniversalNFTCore for shared logic & with Zeta Gateway interfaces

  NOTE:
  - The Solana Anchor program MUST encode payloads as ABI-compatible bytes so EVM side can decode with `abi.decode`.
  - Recommended payload ABI (for Solana -> EVM messages):
    abi.encode(originTokenId (bytes32),
               originMint (bytes32),
               recipient (bytes),     // will be bytes(32) with EVM address zero-left-padded or last-20-bytes contain EVM address
               string uri)

  - This contract intentionally does *not* attempt to reproduce Solana-side token id generation.
    Solana is responsible for generating a stable canonical bytes32 originTokenId.
*/

import {ERC721Upgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC721/ERC721Upgradeable.sol";
import {ERC721BurnableUpgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC721/extensions/ERC721BurnableUpgradeable.sol";
import {ERC721EnumerableUpgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC721/extensions/ERC721EnumerableUpgradeable.sol";
import {ERC721PausableUpgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC721/extensions/ERC721PausableUpgradeable.sol";
import {ERC721URIStorageUpgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC721/extensions/ERC721URIStorageUpgradeable.sol";
import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {OwnableUpgradeable} from "@openzeppelin/contracts-upgradeable/access/OwnableUpgradeable.sol";
import {UUPSUpgradeable} from "@openzeppelin/contracts-upgradeable/proxy/utils/UUPSUpgradeable.sol";

// Core and gateway interfaces from repo (assumed present)
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/UniversalContract.sol";
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/IGatewayZEVM.sol";
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/IWZETA.sol";
import "@zetachain/protocol-contracts/contracts/zevm/GatewayZEVM.sol";
import "@zetachain/protocol-contracts/contracts/Revert.sol";
import {SwapHelperLib} from "@zetachain/toolkit/contracts/SwapHelperLib.sol";

// Import additional types needed for EVM message handling
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/IZRC20.sol";
import "../shared/UniversalNFTEvents.sol";

contract UniversalNFTSolana is
    UniversalContract,
    ERC721Upgradeable,
    ERC721URIStorageUpgradeable,
    OwnableUpgradeable,
    UniversalNFTEvents
{
    // Gateway and core references
    GatewayZEVM public gateway;
    address public uniswapRouter;
    uint256 public gasLimitAmount;
    mapping(address => bytes) public connected;

    // Solana-specific functionality
    mapping(bytes32 => uint256) public originToLocal;
    mapping(uint256 => bytes32) public localToOrigin;
    mapping(bytes32 => bool) public processedOrigin;
    uint256 private _localCounter;

    // Events
    event SolanaNFTReceived(bytes32 indexed originTokenId, bytes32 indexed originMint, uint256 indexed localTokenId, address recipient, string uri);
    event SolanaNFTReverted(bytes32 indexed originTokenId, uint256 indexed localTokenId, address indexed originalReceiver, string uri);

    // Custom errors
    error InvalidSolanaPayload();
    error SolanaMintAlreadyProcessed(bytes32 originTokenId);
    error InvalidRecipientLength();
    error Unauthorized();
    error InvalidAddress();
    error InvalidGasLimit();

    // Modifiers
    modifier onlyGateway() {
        if (msg.sender != address(gateway)) revert Unauthorized();
        _;
    }

    /// @custom:oz-upgrades-unsafe-allow constructor
    constructor() {
        _disableInitializers();
    }

    /**
     * @notice Entrypoint called by Zeta gateway on inbound cross-chain messages
     * @dev Handles both Solana and EVM messages by detecting payload format
     */
    function onCall(
        MessageContext calldata context,
        address zrc20,
        uint256 amount,
        bytes calldata message
    ) external onlyGateway {
        // Check if this is a Solana-originated message by attempting to decode Solana payload
        if (_isSolanaMessage(message)) {
            _handleSolanaMessage(context, zrc20, amount, message);
        } else {
            // For EVM messages, handle using UniversalNFTCore-style logic
            _handleEVMMessage(context, zrc20, amount, message);
        }
    }

    /**
     * @notice Handle revert messages (callable by gateway)
     * @dev Since we can't override UniversalNFTCore's onRevert, we implement our own logic
     */
    function onRevert(RevertContext calldata context) external onlyGateway {
        // Check if this is a Solana revert message
        if (_isSolanaRevert(context.revertMessage)) {
            _handleSolanaRevert(context);
        } else {
            // For EVM reverts, handle using UniversalNFTCore-style logic
            _handleEVMRevert(context);
        }
    }

    // Internal function to handle EVM messages (delegates to parent logic)
    function _handleEVMMessage(
        MessageContext calldata context,
        address zrc20,
        uint256 amount,
        bytes calldata message
    ) internal {
        // Replicate the parent onCall logic here since we can't call super
        if (keccak256(context.sender) != keccak256(connected[zrc20])) {
            revert("Unauthorized");
        }

        (
            address destination,
            address receiver,
            uint256 tokenId,
            string memory uri,
            address sender
        ) = abi.decode(message, (address, address, uint256, string, address));

        if (destination == address(0)) {
            _safeMint(receiver, tokenId);
            _setTokenURI(tokenId, uri);
            emit TokenTransferReceived(receiver, tokenId, uri);
        } else {
            (address gasZRC20, uint256 gasFee) = IZRC20(destination)
                .withdrawGasFeeWithGasLimit(gasLimitAmount);
            if (destination != gasZRC20) revert("InvalidAddress");

            uint256 out = SwapHelperLib.swapExactTokensForTokens(
                uniswapRouter,
                zrc20,
                amount,
                destination,
                0
            );

            if (!IZRC20(destination).approve(address(gateway), out)) {
                revert("ApproveFailed");
            }
            gateway.withdrawAndCall(
                connected[destination],
                out - gasFee,
                destination,
                abi.encode(receiver, tokenId, uri, out - gasFee, sender),
                CallOptions(gasLimitAmount, false),
                RevertOptions(
                    address(this),
                    true,
                    address(0),
                    abi.encode(receiver, tokenId, uri, sender),
                    0
                )
            );
        }
        emit TokenTransferToDestination(receiver, destination, tokenId, uri);
    }

    // Internal function to handle EVM reverts (delegates to parent logic)
    function _handleEVMRevert(RevertContext calldata context) internal {
        // Replicate the parent onRevert logic here since we can't call super
        (, uint256 tokenId, string memory uri, address sender) = abi.decode(
            context.revertMessage,
            (address, uint256, string, address)
        );
        _safeMint(sender, tokenId);
        _setTokenURI(tokenId, uri);
        emit TokenTransferReverted(
            sender,
            tokenId,
            uri,
            context.asset,
            context.amount
        );

        if (context.amount > 0 && context.asset != address(0)) {
            if (!IZRC20(context.asset).transfer(sender, context.amount)) {
                revert("TokenRefundFailed");
            }
        }
    }


    /**
     * @notice Initialize the contract (upgradeable)
     * @dev Calls initializer of UniversalNFTCore and ERC721-related initializers
     */
    function initialize(
        address initialOwner,
        string memory name_,
        string memory symbol_,
        address payable gatewayAddress,
        uint256 gasLimit,
        address uniswapRouterAddress
    ) public initializer {
        // Initialize ERC721 components
        __ERC721_init(name_, symbol_);
        __ERC721URIStorage_init();
        __Ownable_init(initialOwner);

        // Initialize gateway and settings
        if (gatewayAddress == address(0) || uniswapRouterAddress == address(0)) {
            revert("InvalidAddress");
        }
        if (gasLimit == 0) {
            revert("InvalidGasLimit");
        }
        gateway = GatewayZEVM(payable(gatewayAddress));
        uniswapRouter = uniswapRouterAddress;
        gasLimitAmount = gasLimit;
    }

    // ----------------------------
    // Internal helpers
    // ----------------------------

    /**
     * @dev Determine whether message is a Solana-originated payload by attempting to decode it
     */
    function _isSolanaMessage(bytes calldata message) internal view returns (bool) {
        // Try to decode as Solana payload format: (bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
        // This is more reliable than checking chain IDs since Solana payloads have a specific format
        if (message.length < 128) { // Minimum length for (bytes32, bytes32, bytes20, string)
            return false;
        }

        // Attempt to decode - if it succeeds, it's likely a Solana message
        try this._decodeSolanaPayload(message) returns (bytes32, bytes32, bytes memory, string memory) {
            return true;
        } catch {
            return false;
        }
    }

    /**
     * @dev Helper function to decode Solana payload for validation
     */
    function _decodeSolanaPayload(bytes calldata message) external pure returns (bytes32, bytes32, bytes memory, string memory) {
        return abi.decode(message, (bytes32, bytes32, bytes, string));
    }

    /**
     * @dev Determine whether revert message is Solana format by attempting to decode it
     */
    function _isSolanaRevert(bytes calldata revertMessage) internal view returns (bool) {
        // Try to decode as Solana revert format: (bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
        if (revertMessage.length < 128) {
            return false;
        }

        try this._decodeSolanaPayload(revertMessage) returns (bytes32, bytes32, bytes memory, string memory) {
            return true;
        } catch {
            return false;
        }
    }

    /**
     * @notice Internal processing of Solana-originated message
     * Expected ABI payload encoding (must be matched by Solana-side encoder):
     *   abi.encode(bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
     *
     * recipient: should carry either a 32-byte value with EVM address right-aligned in last 20 bytes,
     *            or exactly 20 bytes containing EVM address. For simplicity, prefer 32 bytes with left padding.
     */
    function _handleSolanaMessage(
        MessageContext calldata /* context */,
        address /* zrc20 */,
        uint256 /* amount */,
        bytes calldata message
    ) internal {
        // Decode Solana payload using the helper function
        // Expected format: (bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
        (bytes32 originTokenId, bytes32 originMint, bytes memory recipientBytes, string memory uri) =
            this._decodeSolanaPayload(message);

        // Validate recipient length: prefer 32, accept 20
        if (!(recipientBytes.length == 20 || recipientBytes.length == 32)) {
            revert InvalidRecipientLength();
        }

        // Convert recipient bytes to address (take last 20 bytes)
        address recipient = _bytesToAddress(recipientBytes);

        if (recipient == address(0)) {
            revert InvalidSolanaPayload();
        }

        // Replay protection keyed by originTokenId
        if (processedOrigin[originTokenId]) {
            revert SolanaMintAlreadyProcessed(originTokenId);
        }
        processedOrigin[originTokenId] = true;

        // Map originTokenId -> local numeric id (if already mapped, reuse)
        uint256 localId = originToLocal[originTokenId];
        if (localId == 0) {
            _localCounter += 1;
            localId = _localCounter;
            originToLocal[originTokenId] = localId;
            localToOrigin[localId] = originTokenId;
        }

        // Mint and set metadata
        _safeMint(recipient, localId);
        _setTokenURI(localId, uri);

        emit SolanaNFTReceived(originTokenId, originMint, localId, recipient, uri);

        // If UniversalNFTCore defines TokenTransferReceived event, also emit it by calling a hook if available
        // (We keep this contract minimal — consumers can listen to SolanaNFTReceived)
    }

    /**
     * @notice Handle revert: try to restore/mint back to original recipient.
     * The revert payload should contain at least originTokenId and recipient.
     * Expected revertMessage ABI: abi.encode(bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
     */
    function _handleSolanaRevert(RevertContext calldata context) internal {
        // Attempt to decode Solana revert message
        // If it fails, revert handling is aborted (safer approach)
        (bytes32 originTokenId, bytes32 originMint, bytes memory recipientBytes, string memory uri) =
            this._decodeSolanaPayload(context.revertMessage);

        address originalReceiver = _bytesToAddress(recipientBytes);

        // Unmark processed so the origin can be retried (if appropriate)
        if (processedOrigin[originTokenId]) {
            processedOrigin[originTokenId] = false;
        }

        // If there is already a local mapping and token exists, transfer it back to originalReceiver
        uint256 localId = originToLocal[originTokenId];
        if (localId == 0) {
            // Not minted locally before — create and mint
            _localCounter += 1;
            localId = _localCounter;
            originToLocal[originTokenId] = localId;
            localToOrigin[localId] = originTokenId;
            _safeMint(originalReceiver, localId);
            _setTokenURI(localId, uri);
        } else {
            // If owner differs, transfer token back
            address currentOwner = ownerOf(localId);
            if (currentOwner != originalReceiver) {
                // If token is held by someone else (maybe expected), transfer from currentOwner -> originalReceiver via safeTransferFrom
                // Note: This may fail if the current owner hasn't approved this contract; skip transfer if not approved.
                // Safer option: if currentOwner == address(this) OR approved, then transfer; otherwise emit event and let admin handle.
                // We'll attempt transfer only if contract is owner (meaning token was escrowed here)
                if (currentOwner == address(this)) {
                    _safeTransfer(currentOwner, originalReceiver, localId, "");
                } else {
                    // cannot forcibly transfer an externally-owned token; emit event for manual handling
                }
            }
        }

        emit SolanaNFTReverted(originTokenId, localId, originalReceiver, uri);
    }

    /**
     * @dev Convert a `bytes` (20 or 32 bytes long) to an EVM `address`.
     *      Uses last 20 bytes of provided bytes array.
     */
    function _bytesToAddress(bytes memory b) internal pure returns (address) {
        if (b.length < 20) {
            return address(0);
        }
        uint256 start = b.length - 20;
        uint256 addr;
        // copy 20 bytes into uint256
        assembly {
            addr := mload(add(add(b, 0x20), start))
        }
        return address(uint160(uint256(addr)));
    }

    // Upgrade authorization
    function _authorizeUpgrade(address newImplementation) internal onlyOwner {}

    // Allow receiving native tokens (ZETA) for gas/payment flows
    receive() external payable {}

    /**
     * @notice Get origin (bytes32) for a local token id
     */
    function originOf(uint256 localId) external view returns (bytes32) {
        return localToOrigin[localId];
    }

    /**
     * @notice Get local token id for a given origin bytes32 (0 if not minted)
     */
    function localOf(bytes32 originTokenId) external view returns (uint256) {
        return originToLocal[originTokenId];
    }

    // Required ERC721 overrides
    function supportsInterface(bytes4 interfaceId) public view override(ERC721Upgradeable, ERC721URIStorageUpgradeable) returns (bool) {
        return super.supportsInterface(interfaceId);
    }

    function tokenURI(uint256 tokenId) public view override(ERC721Upgradeable, ERC721URIStorageUpgradeable) returns (string memory) {
        return super.tokenURI(tokenId);
    }
}
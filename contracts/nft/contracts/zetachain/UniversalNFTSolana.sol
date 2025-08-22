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
import "./UniversalNFTCore.sol";
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/UniversalContract.sol";
import "@zetachain/protocol-contracts/contracts/Revert.sol";

contract UniversalNFTSolana is
    Initializable,
    ERC721Upgradeable,
    ERC721URIStorageUpgradeable,
    ERC721EnumerableUpgradeable,
    ERC721PausableUpgradeable,
    OwnableUpgradeable,
    ERC721BurnableUpgradeable,
    UUPSUpgradeable,
    UniversalNFTCore,
    UniversalContract
{
    // Mapping from origin bytes32 token id (canonical id from Solana) -> local ERC721 id
    mapping(bytes32 => uint256) public originToLocal;
    // Reverse mapping (local id -> origin bytes32). Useful for UI / traceability
    mapping(uint256 => bytes32) public localToOrigin;
    // Replay protection keyed by origin bytes32 token id
    mapping(bytes32 => bool) public processedOrigin;

    // Local monotonically increasing counter for numeric ERC721 ids
    uint256 private _localCounter;

    // Events
    event SolanaNFTReceived(bytes32 indexed originTokenId, bytes32 indexed originMint, uint256 indexed localTokenId, address recipient, string uri);
    event SolanaNFTReverted(bytes32 indexed originTokenId, uint256 indexed localTokenId, address indexed originalReceiver, string uri);

    // Custom errors
    error InvalidSolanaPayload();
    error SolanaMintAlreadyProcessed(bytes32 originTokenId);
    error InvalidRecipientLength();

    /// @custom:oz-upgrades-unsafe-allow constructor
    constructor() {
        _disableInitializers();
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
        __ERC721_init(name_, symbol_);
        __ERC721Enumerable_init();
        __ERC721URIStorage_init();
        __ERC721Pausable_init();
        __Ownable_init();
        __ERC721Burnable_init();
        __UUPSUpgradeable_init();

        // UniversalNFTCore initializer (assumes this function exists there)
        __UniversalNFTCore_init(gatewayAddress, gasLimit, uniswapRouterAddress);

        // Set owner if provided
        if (initialOwner != address(0)) {
            _transferOwnership(initialOwner);
        }
    }

    /**
     * @notice Entrypoint called by Zeta gateway on inbound cross-chain messages
     * @dev Delegates to Solana handler if chainID matches Solana; otherwise uses core behavior
     */
    function onCall(
        MessageContext calldata context,
        address zrc20,
        uint256 amount,
        bytes calldata message
    ) external override onlyGateway {
        // Replace magic numbers with named constants if available in your environment/config.
        // Here we detect Solana via chainID (example IDs used by the project)
        // If context.chainID corresponds to Solana (devnet or other) handle here
        if (_isSolanaChain(context.chainID)) {
            _handleSolanaMessage(context, zrc20, amount, message);
        } else {
            // Use core EVM path
            super.onCall(context, zrc20, amount, message);
        }
    }

    /**
     * @notice Handle revert messages (callable by gateway)
     */
    function onRevert(RevertContext calldata context) external override onlyGateway {
        // If revert from Solana, handle accordingly
        if (_isSolanaRevert(context.revertMessage)) {
            _handleSolanaRevert(context);
        } else {
            super.onRevert(context);
        }
    }

    // ----------------------------
    // Internal helpers
    // ----------------------------

    /**
     * @dev Determine whether chain id belongs to Solana environment.
     *      You should replace the sample checks with authoritative chain IDs or a config mapping.
     */
    function _isSolanaChain(uint256 chainId) internal pure returns (bool) {
        // Example values — replace with actual chain IDs used in your system
        // e.g., devnet = 1, mainnet=2 etc. Use constants or read from config in production.
        return (chainId == 501 || chainId == 103);
    }

    /**
     * @dev Determine whether revert message likely originates from Solana
     */
    function _isSolanaRevert(bytes calldata revertMessage) internal pure returns (bool) {
        // Very loose check — ensure your Solana revert format is known and robustly checked
        return revertMessage.length >= 32; // at minimum must contain an originTokenId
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
        // Safely decode with ABI. If Solana encodes differently, change decoding accordingly.
        // We expect: (bytes32 originTokenId, bytes32 originMint, bytes recipient, string uri)
        bytes32 originTokenId;
        bytes32 originMint;
        bytes memory recipientBytes;
        string memory uri;

        // Try decode and revert on failure
        try abi.decode(message, (bytes32, bytes32, bytes, string)) returns (bytes32 _originTokenId, bytes32 _originMint, bytes memory _recipient, string memory _uri) {
            originTokenId = _originTokenId;
            originMint = _originMint;
            recipientBytes = _recipient;
            uri = _uri;
        } catch {
            // If decode failed, try an alternate legacy decode (if necessary), otherwise revert
            revert InvalidSolanaPayload();
        }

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
        bytes32 originTokenId;
        bytes32 originMint;
        bytes memory recipientBytes;
        string memory uri;

        // Attempt decode
        try abi.decode(context.revertMessage, (bytes32, bytes32, bytes, string)) returns (bytes32 _originTokenId, bytes32 _originMint, bytes memory _recipient, string memory _uri) {
            originTokenId = _originTokenId;
            originMint = _originMint;
            recipientBytes = _recipient;
            uri = _uri;
        } catch {
            // If cannot decode, revert silently (or emit) — safer to abort revert handling
            return;
        }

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

    // ----------------------------
    // ERC721 overrides & admin
    // ----------------------------

    function _beforeTokenTransfer(address from, address to, uint256 tokenId) internal override(ERC721Upgradeable, ERC721PausableUpgradeable, ERC721EnumerableUpgradeable) {
        super._beforeTokenTransfer(from, to, tokenId);
    }

    function supportsInterface(bytes4 interfaceId) public view override(ERC721Upgradeable, ERC721EnumerableUpgradeable, ERC721URIStorageUpgradeable, UniversalNFTCore) returns (bool) {
        return super.supportsInterface(interfaceId);
    }

    function tokenURI(uint256 tokenId) public view override(ERC721Upgradeable, ERC721URIStorageUpgradeable, UniversalNFTCore) returns (string memory) {
        return super.tokenURI(tokenId);
    }

    // Upgrade authorization
    function _authorizeUpgrade(address newImplementation) internal override onlyOwner {}

    // Pause/unpause helpers
    function pause() public onlyOwner {
        _pause();
    }

    function unpause() public onlyOwner {
        _unpause();
    }

    // Allow receiving native tokens (ZETA) for gas/payment flows
    receive() external payable {}

    // ----------------------------
    // View helpers
    // ----------------------------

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
}
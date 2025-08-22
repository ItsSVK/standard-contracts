// SPDX-License-Identifier: MIT
pragma solidity 0.8.26;

import "@openzeppelin/contracts-upgradeable/token/ERC721/ERC721Upgradeable.sol";
import "@openzeppelin/contracts-upgradeable/token/ERC721/extensions/ERC721URIStorageUpgradeable.sol";
import "@openzeppelin/contracts-upgradeable/access/OwnableUpgradeable.sol";
import "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import "@openzeppelin/contracts-upgradeable/utils/ReentrancyGuardUpgradeable.sol";

import "@zetachain/protocol-contracts/contracts/zevm/interfaces/UniversalContract.sol";
import "@zetachain/protocol-contracts/contracts/zevm/interfaces/IGatewayZEVM.sol";
import "@zetachain/protocol-contracts/contracts/Revert.sol";
import "@zetachain/protocol-contracts/contracts/zevm/GatewayZEVM.sol";

import "../shared/UniversalNFTEvents.sol";

/**
 * @title UniversalNFTReceiver
 * @dev A contract that receives NFTs from Solana chain via ZetaChain messaging.
 * This contract implements the UniversalContract interface to handle cross-chain NFT transfers.
 */
contract UniversalNFTReceiver is
    Initializable,
    ERC721Upgradeable,
    ERC721URIStorageUpgradeable,
    OwnableUpgradeable,
    UniversalContract,
    UniversalNFTEvents,
    ReentrancyGuardUpgradeable
{
    // Gateway contract for cross-chain interactions
    GatewayZEVM public gateway;

    // Gas limit for cross-chain operations
    uint256 public gasLimitAmount;

    // Indicates this contract implements a Universal Contract
    bool public constant isUniversal = true;

    // Counter for token IDs
    uint256 private _nextTokenId;

    // Mapping to track original Solana mints to prevent duplicates
    mapping(bytes32 => bool) public processedSolanaMints;

    // Events
    event SolanaNFTReceived(
        bytes32 indexed solanaMint,
        uint256 indexed tokenId,
        address indexed recipient,
        string uri
    );

    event SolanaNFTReverted(
        bytes32 indexed solanaMint,
        uint256 indexed tokenId,
        address indexed originalRecipient
    );

    // Errors
    error UnauthorizedCaller();
    error InvalidAddress();
    error InvalidGasLimit();
    error SolanaMintAlreadyProcessed(bytes32 solanaMint);
    error InvalidPayload();

    modifier onlyGateway() {
        if (msg.sender != address(gateway)) revert UnauthorizedCaller();
        _;
    }

    /// @custom:oz-upgrades-unsafe-allow constructor
    constructor() {
        _disableInitializers();
    }

    /**
     * @notice Initialize the contract
     * @param initialOwner The owner of the contract
     * @param name The name of the NFT collection
     * @param symbol The symbol of the NFT collection
     * @param gatewayAddress The address of the ZetaChain gateway
     * @param gasLimit The gas limit for cross-chain operations
     */
    function initialize(
        address initialOwner,
        string memory name,
        string memory symbol,
        address payable gatewayAddress,
        uint256 gasLimit
    ) public initializer {
        __ERC721_init(name, symbol);
        __ERC721URIStorage_init();
        __Ownable_init(initialOwner);
        __ReentrancyGuard_init();

        if (gatewayAddress == address(0)) revert InvalidAddress();
        if (gasLimit == 0) revert InvalidGasLimit();

        gateway = GatewayZEVM(gatewayAddress);
        gasLimitAmount = gasLimit;
    }

    /**
     * @notice Set the gas limit for cross-chain operations
     * @param gasLimit New gas limit value
     */
    function setGasLimit(uint256 gasLimit) external onlyOwner {
        if (gasLimit == 0) revert InvalidGasLimit();
        gasLimitAmount = gasLimit;
    }

    /**
     * @notice Set the gateway address
     * @param gatewayAddress New gateway address
     */
    function setGateway(address payable gatewayAddress) external onlyOwner {
        if (gatewayAddress == address(0)) revert InvalidAddress();
        gateway = GatewayZEVM(gatewayAddress);
    }

    /**
     * @notice Handle incoming cross-chain NFT transfers from Solana
     * @dev This function is called by the Gateway contract when receiving messages from Solana
     * @param context Message context containing sender and chain information
     * @param zrc20 ZRC-20 token address (should be address(0) for NFT transfers)
     * @param amount Amount of tokens (should be 0 for NFT transfers)
     * @param message Encoded payload containing NFT metadata
     */
    function onCall(
        MessageContext calldata context,
        address zrc20,
        uint256 amount,
        bytes calldata message
    ) external override onlyGateway nonReentrant {
        // Verify this is from Solana chain (chain ID 501 for Solana mainnet, 103 for devnet)
        if (context.chainID != 501 && context.chainID != 103) {
            revert UnauthorizedCaller();
        }

        // Decode the Solana NFT payload
        // Expected format: [20 bytes receiver] + [32 bytes origin_mint] + [8 bytes token_id] + [200 bytes uri]
        if (message.length < 260) { // 20 + 32 + 8 + 200 = 260 minimum
            revert InvalidPayload();
        }

        // Extract receiver (first 20 bytes)
        address receiver;
        assembly {
            receiver := mload(add(message.offset, 20))
        }

        // Extract origin mint (next 32 bytes)
        bytes32 solanaMint;
        assembly {
            solanaMint := mload(add(message.offset, 52))
        }

        // Extract token ID (next 8 bytes)
        uint256 solanaTokenId;
        assembly {
            solanaTokenId := mload(add(message.offset, 60))
        }

        // Extract URI (remaining bytes, up to 200)
        string memory uri;
        if (message.length >= 260) {
            bytes memory uriBytes = new bytes(200);
            for (uint256 i = 0; i < 200 && 260 + i < message.length; i++) {
                uriBytes[i] = message[260 + i];
            }
            uri = string(uriBytes);
        }

        // Clean null bytes from URI
        uri = _cleanString(uri);

        // Check if this Solana mint has already been processed to prevent duplicates
        if (processedSolanaMints[solanaMint]) {
            revert SolanaMintAlreadyProcessed(solanaMint);
        }

        // Mark as processed
        processedSolanaMints[solanaMint] = true;

        // Generate a unique token ID for this chain
        uint256 localTokenId = _generateTokenId(solanaMint, solanaTokenId);

        // Mint NFT to the recipient
        _safeMint(receiver, localTokenId);
        _setTokenURI(localTokenId, uri);

        emit SolanaNFTReceived(solanaMint, localTokenId, receiver, uri);
        emit TokenTransferReceived(receiver, localTokenId, uri);
    }

    /**
     * @notice Handle failed cross-chain transfers
     * @dev This function is called when a cross-chain transfer fails
     * @param context Revert context containing failure information
     */
    function onRevert(RevertContext calldata context) external onlyGateway nonReentrant {
        // Decode the revert message to get original transfer details
        if (context.revertMessage.length < 52) { // 20 + 32 bytes minimum
            return; // Silent fail for invalid revert messages
        }

        // Extract original receiver
        address originalReceiver;
        assembly {
            originalReceiver := mload(add(context.revertMessage.offset, 20))
        }

        // Extract Solana mint
        bytes32 solanaMint;
        assembly {
            solanaMint := mload(add(context.revertMessage.offset, 52))
        }

        // Extract token ID if available
        uint256 localTokenId = 0;
        if (context.revertMessage.length >= 60) {
            assembly {
                localTokenId := mload(add(context.revertMessage.offset, 60))
            }
        }

        // Remove from processed mints to allow retry
        processedSolanaMints[solanaMint] = false;

        emit SolanaNFTReverted(solanaMint, localTokenId, originalReceiver);
        emit TokenTransferReverted(originalReceiver, localTokenId, "", context.asset, context.amount);
    }

    /**
     * @notice Generate a unique token ID for local chain
     * @param solanaMint The original Solana mint address
     * @param solanaTokenId The original Solana token ID
     * @return A unique token ID for this chain
     */
    function _generateTokenId(bytes32 solanaMint, uint256 solanaTokenId) internal returns (uint256) {
        // Create a hash from Solana mint and token ID to ensure uniqueness
        bytes32 hash = keccak256(abi.encodePacked(solanaMint, solanaTokenId, block.timestamp, _nextTokenId++));
        return uint256(hash) % (2**128); // Keep within reasonable bounds for NFT token IDs
    }

    /**
     * @notice Clean null bytes from a string
     * @param input The input string
     * @return Cleaned string without trailing null bytes
     */
    function _cleanString(string memory input) internal pure returns (string memory) {
        bytes memory inputBytes = bytes(input);
        uint256 length = inputBytes.length;

        // Find the last non-null character
        while (length > 0 && inputBytes[length - 1] == 0) {
            length--;
        }

        // Create new bytes array with the correct length
        bytes memory result = new bytes(length);
        for (uint256 i = 0; i < length; i++) {
            result[i] = inputBytes[i];
        }

        return string(result);
    }

    /**
     * @notice Check if a Solana mint has been processed
     * @param solanaMint The Solana mint to check
     * @return True if the mint has been processed
     */
    function isMintProcessed(bytes32 solanaMint) external view returns (bool) {
        return processedSolanaMints[solanaMint];
    }

    // The following functions are overrides required by Solidity.

    function _update(
        address to,
        uint256 tokenId,
        address auth
    )
        internal
        override(ERC721Upgradeable, ERC721URIStorageUpgradeable)
        returns (address)
    {
        return super._update(to, tokenId, auth);
    }

    function _increaseBalance(
        address account,
        uint128 value
    ) internal override(ERC721Upgradeable) {
        super._increaseBalance(account, value);
    }

    function tokenURI(
        uint256 tokenId
    )
        public
        view
        override(ERC721Upgradeable, ERC721URIStorageUpgradeable)
        returns (string memory)
    {
        return super.tokenURI(tokenId);
    }

    function supportsInterface(
        bytes4 interfaceId
    )
        public
        view
        override(ERC721Upgradeable, ERC721URIStorageUpgradeable)
        returns (bool)
    {
        return super.supportsInterface(interfaceId);
    }

    function _authorizeUpgrade(
        address newImplementation
    ) internal override onlyOwner {}

    // Allow receiving ZETA for gas payments
    receive() external payable {}
}

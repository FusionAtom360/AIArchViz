// SPDX-License-Identifier: MIT
// The GLB files of the Scene Package: float positions and uint32 triangle
// indices, nothing else (the model files have their own reader).

#include "ArchVizPackageJson.h"
#include "ArchVizScenePackage.h"

namespace ArchViz
{
	namespace
	{
		using namespace PackageJson;

		constexpr double CmPerM = 100;

		/** The bytes of accessor `Index`, tightly packed items of `ItemSize`. */
		bool AccessorBytes(const FObjects& Accessors, const FObjects& Views, TConstArrayView<uint8> Bin,
			int64 Index, const TCHAR* Type, int32 ComponentType, int64 ItemSize,
			const uint8*& Out, int64& OutCount)
		{
			if (!Accessors.IsValidIndex(static_cast<int32>(Index)))
			{
				return false;
			}
			const FJsonObject& Accessor = *Accessors[static_cast<int32>(Index)];
			FString FoundType;
			int64 FoundComponent = 0, View = 0, Offset = 0;
			if (!Accessor.TryGetStringField(TEXT("type"), FoundType) || FoundType != Type ||
				!Count(Accessor, TEXT("componentType"), FoundComponent) || FoundComponent != ComponentType ||
				!Count(Accessor, TEXT("count"), OutCount) || !Count(Accessor, TEXT("bufferView"), View) ||
				!Count(Accessor, TEXT("byteOffset"), Offset, 0) || !Views.IsValidIndex(static_cast<int32>(View)))
			{
				return false;
			}
			const FJsonObject& BufferView = *Views[static_cast<int32>(View)];
			int64 Start = 0, Length = 0;
			if (BufferView.HasField(TEXT("byteStride")) || !Count(BufferView, TEXT("byteOffset"), Start, 0) ||
				!Count(BufferView, TEXT("byteLength"), Length) || Start + Length > Bin.Num() ||
				Offset + OutCount * ItemSize > Length)
			{
				return false;
			}
			Out = Bin.GetData() + Start + Offset;
			return true;
		}

		uint32 ReadU32(const uint8* At)
		{
			return At[0] | (At[1] << 8) | (At[2] << 16) | (static_cast<uint32>(At[3]) << 24);
		}
	}

	bool ReadGlb(TConstArrayView<uint8> Bytes, FMesh& Out, FString& Error)
	{
		Out = FMesh();
		const int64 Size = Bytes.Num();
		const uint8* Data = Bytes.GetData();
		if (Size < 20 || FMemory::Memcmp(Data, "glTF", 4) != 0 || ReadU32(Data + 4) != 2 ||
			ReadU32(Data + 8) != Size || FMemory::Memcmp(Data + 16, "JSON", 4) != 0)
		{
			return Fail(Error, TEXT("not a glTF 2.0 binary file"));
		}
		const int64 JsonLength = ReadU32(Data + 12);
		const int64 BinHeader = 20 + JsonLength;
		if (BinHeader + 8 > Size || FMemory::Memcmp(Data + BinHeader + 4, "BIN\0", 4) != 0 ||
			BinHeader + 8 + ReadU32(Data + BinHeader) > Size)
		{
			return Fail(Error, TEXT("GLB chunks do not fit the file"));
		}
		const TConstArrayView<uint8> Bin(Data + BinHeader + 8, static_cast<int32>(ReadU32(Data + BinHeader)));

		const FUTF8ToTCHAR Text(reinterpret_cast<const ANSICHAR*>(Data + 20), static_cast<int32>(JsonLength));
		TSharedPtr<FJsonObject> Root;
		FObjects Meshes, Accessors, Views;
		if (!ParseObject(FString(Text.Length(), Text.Get()), Root) || !Objects(*Root, TEXT("meshes"), Meshes) ||
			!Objects(*Root, TEXT("accessors"), Accessors) || !Objects(*Root, TEXT("bufferViews"), Views))
		{
			return Fail(Error, TEXT("GLB JSON has no meshes, accessors or bufferViews"));
		}

		for (const TSharedPtr<FJsonObject>& Mesh : Meshes)
		{
			FObjects Primitives;
			if (!Objects(*Mesh, TEXT("primitives"), Primitives))
			{
				return Fail(Error, TEXT("GLB mesh has no primitives"));
			}
			for (const TSharedPtr<FJsonObject>& Primitive : Primitives)
			{
				const TSharedPtr<FJsonObject>* Attributes = nullptr;
				int64 Position = 0, Index = 0, VertexCount = 0, IndexCount = 0;
				const uint8* Vertices = nullptr;
				const uint8* Indices = nullptr;
				if (!Primitive->TryGetObjectField(TEXT("attributes"), Attributes) ||
					!Count(**Attributes, TEXT("POSITION"), Position) || !Count(*Primitive, TEXT("indices"), Index) ||
					!AccessorBytes(Accessors, Views, Bin, Position, TEXT("VEC3"), 5126, 12, Vertices, VertexCount) ||
					!AccessorBytes(Accessors, Views, Bin, Index, TEXT("SCALAR"), 5125, 4, Indices, IndexCount) ||
					IndexCount % 3 != 0)
				{
					return Fail(Error, TEXT("GLB primitive is not float positions with uint32 triangle indices"));
				}
				FMeshPart Part;
				Part.First = Out.Indices.Num();
				Part.Num = static_cast<int32>(IndexCount);
				const TSharedPtr<FJsonObject>* Extras = nullptr;
				if (Primitive->TryGetObjectField(TEXT("extras"), Extras) &&
					(*Extras)->TryGetStringField(TEXT("face"), Part.Face) && Part.Face != TEXT("left") &&
					Part.Face != TEXT("right"))
				{
					return Fail(Error, TEXT("GLB primitive's face is not left or right"));
				}
				Out.Parts.Add(MoveTemp(Part));

				const int32 First = Out.Positions.Num();
				for (int64 I = 0; I < VertexCount; ++I)
				{
					float P[3];
					FMemory::Memcpy(P, Vertices + I * 12, sizeof(P));
					Out.Positions.Add(FVector(P[0], P[2], P[1]) * CmPerM);
				}
				for (int64 I = 0; I < IndexCount; ++I)
				{
					const uint32 V = ReadU32(Indices + I * 4);
					if (V >= VertexCount)
					{
						return Fail(Error, TEXT("GLB index is past the vertices"));
					}
					Out.Indices.Add(First + static_cast<int32>(V));
				}
			}
		}
		return true;
	}
}

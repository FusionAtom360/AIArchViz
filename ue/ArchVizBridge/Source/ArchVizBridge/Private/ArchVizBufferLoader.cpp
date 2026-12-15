// SPDX-License-Identifier: MIT
// Path C (spec 12.1): the mesh components hold the GLB's own triangles.
// Nothing is derived from profiles or parameters. Collision is not made from
// these meshes (12.1).

#include "ArchVizLoadCommon.h"
#include "ArchVizRuntime.h"
#include "GameFramework/Actor.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** One section with a vertex per triangle corner, so faces shade flat. */
		void FillSection(UProceduralMeshComponent& Component, const FMesh& Mesh)
		{
			TArray<FVector> Positions, Normals;
			TArray<int32> Triangles;
			for (int32 I = 0; I + 2 < Mesh.Indices.Num(); I += 3)
			{
				const FVector A = Mesh.Positions[Mesh.Indices[I]];
				const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
				const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
				// UE's front faces have the right-hand normal pointing inward.
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Triangles.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Component.CreateMeshSection_LinearColor(0, Positions, Triangles, Normals,
				TArray<FVector2D>(), TArray<FLinearColor>(), TArray<FProcMeshTangent>(), false);
		}

		class FBufferLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				FScene Scene;
				if (!ReadScene(PackageDir, Scene, Error))
				{
					return false;
				}
				// Read every mesh first, so a bad package makes no components.
				TArray<FMesh> Meshes;
				Meshes.SetNum(Scene.Elements.Num());
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FString& Name = Scene.Elements[I].Mesh;
					if (Name.IsEmpty())
					{
						continue;
					}
					TArray<uint8> Bytes;
					if (!FFileHelper::LoadFileToArray(Bytes, *(PackageDir / Name)))
					{
						Error = FString::Printf(TEXT("cannot read %s"), *Name);
						return false;
					}
					if (!ReadGlb(Bytes, Meshes[I], Error))
					{
						Error = FString::Printf(TEXT("%s: %s"), *Name, *Error);
						return false;
					}
				}

				Out.Materials = FMaterialSet::Load(PackageDir, Scene);
				PlaceFiducials(Owner, Scene, Out);
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FElement& Element = Scene.Elements[I];
					AActor* Actor = SpawnElementActor(Owner, Element);
					Out.Actors.Add(Element.Id, Actor);
					if (Element.Mesh.IsEmpty())
					{
						continue;
					}
					UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(Actor);
					Attach(*Actor, *Component, Element.Translation);
					FillSection(*Component, Meshes[I]);
					Out.Elements.Add(Element.Id, Component);

					// A mesh has no slot per face yet: it takes the color of
					// its first slot by name.
					TArray<FString> Slots;
					Element.MaterialSlots.GetKeys(Slots);
					Slots.Sort();
					if (!Out.Materials->Apply(*Component,
							Slots.IsEmpty() ? FString() : Element.MaterialSlots[Slots[0]]))
					{
						Error = TEXT("the master material is missing from this build");
						return false;
					}
				}
				AddCollision(Owner, Scene, Out.Solids, Out.Actors);
				AddLights(Owner, Scene, Out.Lights, Out.Actors);
				StopFixtureShadows(Scene, Out.Elements);
				Out.Proposed = ProposedList(Scene);
				Out.Proposed.Append(Out.Materials->Notes());
				Out.Scene = MoveTemp(Scene);
				return true;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeBufferLoader()
	{
		return MakeUnique<FBufferLoader>();
	}
}
